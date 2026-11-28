// TV tiruan untuk mencoba kontrak TV v0 tanpa perangkat.
//
//   node scripts/fake-tv.mjs                 heartbeat sesuai nextPollSec (30-60 detik)
//   node scripts/fake-tv.mjs --cepat         heartbeat tiap 5 detik
//   node scripts/fake-tv.mjs --server http://127.0.0.1:8080
//
// Token tidak disimpan: setiap dijalankan, TV melakukan pairing baru.

import { createHash, randomUUID } from "node:crypto";

const args = process.argv.slice(2);
const fast = args.includes("--cepat");
const serverIndex = args.indexOf("--server");
const server = serverIndex >= 0 ? args[serverIndex + 1] : "http://127.0.0.1:8080";

const installId = randomUUID();
const appVersion = "tiruan-0.1";
const sleep = (seconds) => new Promise((done) => setTimeout(done, seconds * 1000));
const log = (...parts) => console.log(new Date().toLocaleTimeString("id-ID"), ...parts);

async function call(method, path, { token, headers = {}, body } = {}) {
  const response = await fetch(`${server}/tv/v1${path}`, {
    method,
    headers: {
      ...headers,
      ...(token && { authorization: `Bearer ${token}` }),
      ...(body && { "content-type": "application/json" }),
    },
    body: body && JSON.stringify(body),
  });
  const text = await response.text();
  const data = text ? JSON.parse(text) : null;
  if (!response.ok && response.status !== 304) {
    const error = new Error(data?.error?.message ?? `HTTP ${response.status}`);
    error.code = data?.error?.code;
    throw error;
  }
  return { status: response.status, data, etag: response.headers.get("etag") };
}

/** Seperti TV asli: unduh gambar lalu cocokkan sha256-nya. */
async function checkMedia(media) {
  try {
    const response = await fetch(media.url);
    if (!response.ok) return `gagal diunduh (HTTP ${response.status})`;
    const bytes = Buffer.from(await response.arrayBuffer());
    const digest = createHash("sha256").update(bytes).digest("hex");
    return digest === media.sha256 ? "terunduh, sha256 cocok" : "sha256 TIDAK COCOK";
  } catch (error) {
    return `gagal diunduh (${error.message})`;
  }
}

async function describe(config) {
  const { theme, menus, contents } = config;
  if (theme) {
    const { primary, accent, background } = theme.colors;
    log(`  Tema ${theme.layoutTemplate}: ${primary} / ${accent} / ${background}`);
    for (const [name, media] of [["Logo", theme.logo], ["Latar", theme.background]]) {
      if (media) log(`  ${name}: ${await checkMedia(media)}`);
    }
  }
  const items = (menuId) => contents.filter((c) => c.menuId === menuId);
  const groups = menus.map((m) => [m.label.id, items(m.id)]);
  if (items(null).length) groups.push(["(tanpa menu)", items(null)]);
  for (const [label, list] of groups) {
    log(`  Menu ${label}: ${list.length} konten`);
    for (const content of list) {
      const image = content.media ? `, gambar ${await checkMedia(content.media)}` : "";
      const schedule = content.startsAt || content.endsAt ? ", berjadwal" : "";
      log(`    - [${content.type}] ${content.title.id}${schedule}${image}`);
    }
  }
}

const sourceText = (list) =>
  list.length ? list.map((s) => `${s.label} (${s.mode})`).join(", ") : "tidak ada";

function describeBroadcast(config) {
  log(`  Sumber TV: ${sourceText(config.tvSources)}`);
  if (!config.channels.length) return;
  log(`  Kanal: ${config.channels.length}`);
  for (const channel of config.channels.slice(0, 10)) {
    const category = config.channelCategories.find((c) => c.id === channel.categoryId)?.name;
    log(`    ${channel.number}. ${channel.name} [${channel.protocol}]${category ? `, ${category}` : ""}`);
  }
  if (config.channels.length > 10) log("    ...");
}

async function pair() {
  const { data } = await call("POST", "/pairings", {
    body: {
      installId,
      appVersion,
      hardware: {
        brand: "Stayloka",
        model: "TV Tiruan",
        androidVersion: "11",
        sdkInt: 30,
        isAndroidTv: true,
      },
    },
  });
  console.log(`\n  KODE PAIRING:  ${data.code.slice(0, 3)} ${data.code.slice(3)}\n`);
  console.log("  Masukkan di Stayloka Console, menu Kamar & TV.\n");

  for (;;) {
    await sleep(data.pollIntervalSec);
    const poll = await call("GET", `/pairings/${data.pairingId}`, {
      headers: { "x-poll-secret": data.pollSecret },
    });
    if (poll.data.status === "claimed") {
      log(`Terhubung ke "${poll.data.propertyName}", kamar ${poll.data.roomNumber}.`);
      return poll.data.deviceToken;
    }
    if (poll.data.status !== "waiting") {
      log(`Kode ${poll.data.status}. Membuat kode baru.`);
      return pair();
    }
  }
}

async function main() {
  const token = await pair();
  const applied = { publishNo: 0, propertyRev: 0, roomRev: 0 };
  let etag;
  let commandResults = [];

  async function loadConfig() {
    const config = await call("GET", "/config", {
      token,
      headers: etag ? { "if-none-match": etag } : {},
    });
    if (config.status === 304) return;
    etag = config.etag;
    applied.publishNo = config.data.publishNo;
    log(`LAYAR TV: "${config.data.property.name}" (publish ke-${config.data.publishNo})`);
    await describe(config.data);
    describeBroadcast(config.data);
  }

  async function loadLive() {
    const { data } = await call("GET", "/live", { token });
    applied.propertyRev = data.propertyRev;
    applied.roomRev = data.roomRev;
    const guest = data.stay?.guestName ?? "kosong";
    log(`Kamar ${data.room.number} "${data.room.name}", tamu: ${guest}`);
    log(
      data.roomTvSources
        ? `  Sumber khusus kamar: ${sourceText(data.roomTvSources)}`
        : "  Sumber khusus kamar: tidak ada, mengikuti daftar dari config",
    );
  }

  await loadConfig();
  await loadLive();
  await call("PUT", "/capabilities", {
    token,
    body: { capabilities: { boot_autostart: true, multicast_ok: false } },
  });
  log("Menunggu perubahan. Tekan Ctrl+C untuk berhenti.");

  for (;;) {
    let wait = 5;
    try {
      const { data } = await call("POST", "/heartbeat", {
        token,
        body: { appVersion, applied, commandResults },
      });
      commandResults = data.commands.map((command) => {
        log(`Perintah diterima: ${command.type}`);
        return { id: command.id, status: "done" };
      });
      if (data.publishNo !== applied.publishNo) await loadConfig();
      if (data.propertyRev !== applied.propertyRev || data.roomRev !== applied.roomRev) {
        await loadLive();
      }
      if (!fast) wait = data.nextPollSec;
    } catch (error) {
      // Hanya device_revoked yang membuat TV menghapus token dan data.
      if (error.code === "device_revoked") {
        log("TV ini sudah dicabut. Token dan data dihapus.");
        return;
      }
      log(`Gagal menghubungi server: ${error.message}. Mencoba lagi.`);
    }
    await sleep(wait);
  }
}

main().catch((error) => {
  console.error(`TV tiruan berhenti: ${error.message}`);
  process.exit(1);
});
