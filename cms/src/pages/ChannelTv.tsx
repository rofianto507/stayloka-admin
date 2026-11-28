import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  api,
  errorMessage,
  OFFLINE_MESSAGE,
  type Assignment,
  type Category,
  type Channel,
  type DeviceProfile,
  type ImportResult,
  type Protocol,
  type Room,
  type Source,
  type SourceMode,
} from "../api/client";
import { Feedback } from "./Feedback";
import { PublishBar } from "./PublishBar";
import { SourceAssignments } from "./SourceAssignments";

const MODES: Record<SourceMode, string> = {
  IPTV: "IPTV (daftar kanal di bawah)",
  TUNER: "Antena / tuner TV",
  APP: "Aplikasi penyedia",
  HDMI: "Decoder lewat HDMI",
};

const PROTOCOLS: Record<Protocol, string> = {
  udp: "UDP multicast",
  hls: "HLS (.m3u8)",
  http: "HTTP",
};

const MAX_M3U_BYTES = 1024 * 1024;

type SourceForm = {
  id?: string;
  mode: SourceMode;
  label: string;
  packageName: string;
  inputId: string;
  enabled: boolean;
};

type ChannelForm = {
  id?: string;
  categoryId: string;
  number: number;
  name: string;
  logoMediaId: string | null;
  streamUrl: string;
  protocol: Protocol;
  enabled: boolean;
};

type CategoryForm = { id?: string; name: string; sortOrder: number };

export type ApiResult = Promise<{ error?: unknown; response: Response }>;

export function ChannelTv({ propertyId }: { propertyId: string }) {
  const [sources, setSources] = useState<Source[] | null>(null);
  const [assignments, setAssignments] = useState<Assignment[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [channels, setChannels] = useState<Channel[]>([]);
  const [rooms, setRooms] = useState<Room[]>([]);
  const [profiles, setProfiles] = useState<DeviceProfile[]>([]);
  const [sourceForm, setSourceForm] = useState<SourceForm | null>(null);
  const [channelForm, setChannelForm] = useState<ChannelForm | null>(null);
  const [categoryForm, setCategoryForm] = useState<CategoryForm | null>(null);
  const [report, setReport] = useState<ImportResult | null>(null);
  const [deleting, setDeleting] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [revision, setRevision] = useState(0);
  const [message, setMessage] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = useCallback(async () => {
    const params = { path: { property_id: propertyId } };
    const base = "/api/v1/properties/{property_id}" as const;
    try {
      const [s, a, c, ch, r, p] = await Promise.all([
        api.GET(`${base}/tv-sources`, { params }),
        api.GET(`${base}/tv-source-assignments`, { params }),
        api.GET(`${base}/channel-categories`, { params }),
        api.GET(`${base}/channels`, { params }),
        api.GET(`${base}/rooms`, { params }),
        api.GET(`${base}/device-profiles`, { params }),
      ]);
      const failed = [s, a, c, ch, r, p].find((result) => !result.data);
      if (failed) return setMessage(errorMessage(failed.error));
      setSources(s.data!);
      setAssignments(a.data!);
      setCategories(c.data!);
      setChannels(ch.data!);
      setRooms(r.data!);
      setProfiles(p.data!);
    } catch {
      setMessage(OFFLINE_MESSAGE);
    }
  }, [propertyId]);

  useEffect(() => {
    void load();
  }, [load]);

  /** Menjalankan satu perubahan lalu memuat ulang data. */
  async function run(action: () => ApiResult, success = "Draft tersimpan. Terbitkan agar tampil di TV.") {
    setBusy(true);
    setMessage(null);
    setNotice(null);
    try {
      const { error, response } = await action();
      if (!response.ok) {
        setMessage(errorMessage(error));
        return false;
      }
      setNotice(success);
      setRevision((n) => n + 1);
      await load();
      return true;
    } catch {
      setMessage(OFFLINE_MESSAGE);
      return false;
    } finally {
      setBusy(false);
      setDeleting(null);
    }
  }

  const path = { property_id: propertyId };

  async function saveSource(event: FormEvent) {
    event.preventDefault();
    if (!sourceForm) return;
    const { id, mode, label, packageName, inputId, enabled } = sourceForm;
    const body = { mode, label, config: { packageName, inputId }, enabled };
    const ok = await run(() =>
      id
        ? api.PUT("/api/v1/properties/{property_id}/tv-sources/{source_id}", {
            params: { path: { ...path, source_id: id } },
            body,
          })
        : api.POST("/api/v1/properties/{property_id}/tv-sources", { params: { path }, body }),
    );
    if (ok) setSourceForm(null);
  }

  async function saveCategory(event: FormEvent) {
    event.preventDefault();
    if (!categoryForm) return;
    const { id, name, sortOrder } = categoryForm;
    const body = { name, sortOrder };
    const ok = await run(() =>
      id
        ? api.PUT("/api/v1/properties/{property_id}/channel-categories/{category_id}", {
            params: { path: { ...path, category_id: id } },
            body,
          })
        : api.POST("/api/v1/properties/{property_id}/channel-categories", {
            params: { path },
            body,
          }),
    );
    if (ok) setCategoryForm(null);
  }

  async function saveChannel(event: FormEvent) {
    event.preventDefault();
    if (!channelForm) return;
    const { id, categoryId, ...rest } = channelForm;
    const body = { ...rest, categoryId: categoryId || null };
    const ok = await run(() =>
      id
        ? api.PUT("/api/v1/properties/{property_id}/channels/{channel_id}", {
            params: { path: { ...path, channel_id: id } },
            body,
          })
        : api.POST("/api/v1/properties/{property_id}/channels", { params: { path }, body }),
    );
    if (ok) setChannelForm(null);
  }

  async function importFile(file: File) {
    setReport(null);
    if (file.size > MAX_M3U_BYTES) return setMessage("File M3U maksimal 1 MB.");
    const content = await file.text();
    await run(async () => {
      const result = await api.POST("/api/v1/properties/{property_id}/channels/import", {
        params: { path },
        body: { content },
      });
      if (result.data) setReport(result.data);
      return result;
    }, "Impor selesai. Terbitkan agar tampil di TV.");
  }

  function actions(id: string, onEdit: () => void, onDelete: () => void) {
    return deleting === id ? (
      <span className="actions">
        <button type="button" className="button" disabled={busy} onClick={onDelete}>
          Ya, hapus
        </button>
        <button type="button" className="link" onClick={() => setDeleting(null)}>
          Batal
        </button>
      </span>
    ) : (
      <span className="actions">
        <button type="button" className="link" onClick={onEdit}>
          Ubah
        </button>
        <button type="button" className="link" onClick={() => setDeleting(id)}>
          Hapus
        </button>
      </span>
    );
  }

  const nextNumber = Math.max(0, ...channels.map((c) => c.number)) + 1;
  const categoryName = (id: string | null | undefined) =>
    categories.find((c) => c.id === id)?.name ?? "Tanpa kategori";

  return (
    <>
      <header>
        <h1>Channel TV</h1>
        <p className="muted">
          Video tidak lewat server Stayloka. Pastikan properti Anda berhak menyiarkan kanalnya.
        </p>
      </header>
      <PublishBar propertyId={propertyId} refreshKey={String(revision)} />
      <Feedback
        error={message}
        notice={notice}
        onCloseError={() => setMessage(null)}
        onCloseNotice={() => setNotice(null)}
      />

      <section className="card">
        <div className="section-head">
          <h2>Sumber TV</h2>
          <button
            type="button"
            className="button"
            onClick={() =>
              setSourceForm({
                mode: "IPTV",
                label: "",
                packageName: "",
                inputId: "",
                enabled: true,
              })
            }
          >
            Tambah sumber
          </button>
        </div>
        {sources === null ? (
          <p className="muted">Memuat…</p>
        ) : sources.length === 0 ? (
          <p className="muted">Belum ada sumber TV.</p>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Nama</th>
                <th>Jenis</th>
                <th>Status</th>
                <th>Tindakan</th>
              </tr>
            </thead>
            <tbody>
              {sources.map((s) => {
                const config = s.config as { packageName?: string; inputId?: string };
                return (
                  <tr key={s.id}>
                    <td>{s.label}</td>
                    <td>{MODES[s.mode]}</td>
                    <td>{s.enabled ? "Aktif" : "Nonaktif"}</td>
                    <td>
                      {actions(
                        s.id,
                        () =>
                          setSourceForm({
                            id: s.id,
                            mode: s.mode,
                            label: s.label,
                            packageName: config.packageName ?? "",
                            inputId: config.inputId ?? "",
                            enabled: s.enabled,
                          }),
                        () =>
                          void run(() =>
                            api.DELETE("/api/v1/properties/{property_id}/tv-sources/{source_id}", {
                              params: { path: { ...path, source_id: s.id } },
                            }),
                          ),
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
        {sourceForm && (
          <form className="subform" onSubmit={saveSource}>
            <h2>{sourceForm.id ? "Ubah sumber" : "Tambah sumber"}</h2>
            <div className="fields">
              <label>
                Jenis
                <select
                  value={sourceForm.mode}
                  onChange={(e) =>
                    setSourceForm({ ...sourceForm, mode: e.target.value as SourceMode })
                  }
                >
                  {Object.entries(MODES).map(([value, label]) => (
                    <option key={value} value={value}>
                      {label}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Nama yang tampil di TV
                <input
                  required
                  maxLength={60}
                  value={sourceForm.label}
                  onChange={(e) => setSourceForm({ ...sourceForm, label: e.target.value })}
                />
              </label>
              {(sourceForm.mode === "APP" || sourceForm.mode === "TUNER") && (
                <label>
                  Nama paket Android{sourceForm.mode === "TUNER" && " (opsional)"}
                  <input
                    required={sourceForm.mode === "APP"}
                    placeholder="com.contoh.app"
                    value={sourceForm.packageName}
                    onChange={(e) =>
                      setSourceForm({ ...sourceForm, packageName: e.target.value })
                    }
                  />
                </label>
              )}
              {sourceForm.mode === "HDMI" && (
                <label>
                  ID input HDMI (opsional)
                  <input
                    value={sourceForm.inputId}
                    onChange={(e) => setSourceForm({ ...sourceForm, inputId: e.target.value })}
                  />
                </label>
              )}
            </div>
            {sourceForm.mode !== "IPTV" && (
              <p className="muted">
                Dukungan jenis ini tergantung model TV. Coba satu unit sebelum dipasang di semua
                kamar.
              </p>
            )}
            <label className="check">
              <input
                type="checkbox"
                checked={sourceForm.enabled}
                onChange={(e) => setSourceForm({ ...sourceForm, enabled: e.target.checked })}
              />
              Aktif
            </label>
            <div className="actions">
              <button className="button" disabled={busy}>
                Simpan draft
              </button>
              <button type="button" className="link" onClick={() => setSourceForm(null)}>
                Batal
              </button>
            </div>
          </form>
        )}
      </section>

      {sources && (
        <SourceAssignments
          sources={sources}
          assignments={assignments}
          rooms={rooms}
          profiles={profiles}
          busy={busy}
          onSave={(body) =>
            run(
              () =>
                api.PUT("/api/v1/properties/{property_id}/tv-source-assignments", {
                  params: { path },
                  body,
                }),
              body.scope === "room"
                ? "Penugasan kamar tersimpan dan langsung berlaku."
                : "Draft tersimpan. Terbitkan agar tampil di TV.",
            )
          }
        />
      )}

      <section className="card">
        <div className="section-head">
          <h2>Kategori kanal</h2>
          <button
            type="button"
            className="button"
            onClick={() => setCategoryForm({ name: "", sortOrder: categories.length + 1 })}
          >
            Tambah kategori
          </button>
        </div>
        {categories.length === 0 ? (
          <p className="muted">Belum ada kategori.</p>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Urutan</th>
                <th>Nama</th>
                <th>Tindakan</th>
              </tr>
            </thead>
            <tbody>
              {categories.map((c) => (
                <tr key={c.id}>
                  <td>{c.sortOrder}</td>
                  <td>{c.name}</td>
                  <td>
                    {actions(
                      c.id,
                      () => setCategoryForm({ id: c.id, name: c.name, sortOrder: c.sortOrder }),
                      () =>
                        void run(() =>
                          api.DELETE(
                            "/api/v1/properties/{property_id}/channel-categories/{category_id}",
                            { params: { path: { ...path, category_id: c.id } } },
                          ),
                        ),
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        {categoryForm && (
          <form className="subform fields" onSubmit={saveCategory}>
            <label>
              Nama kategori
              <input
                required
                maxLength={60}
                value={categoryForm.name}
                onChange={(e) => setCategoryForm({ ...categoryForm, name: e.target.value })}
              />
            </label>
            <label>
              Urutan
              <input
                type="number"
                min={0}
                max={9999}
                required
                value={categoryForm.sortOrder}
                onChange={(e) =>
                  setCategoryForm({ ...categoryForm, sortOrder: Number(e.target.value) })
                }
              />
            </label>
            <span className="actions">
              <button className="button" disabled={busy}>
                Simpan
              </button>
              <button type="button" className="link" onClick={() => setCategoryForm(null)}>
                Batal
              </button>
            </span>
          </form>
        )}
      </section>

      <section className="card">
        <div className="section-head">
          <h2>Daftar kanal IPTV</h2>
          <button
            type="button"
            className="button"
            onClick={() =>
              setChannelForm({
                categoryId: "",
                number: nextNumber,
                name: "",
                logoMediaId: null,
                streamUrl: "",
                protocol: "udp",
                enabled: true,
              })
            }
          >
            Tambah kanal
          </button>
        </div>
        <label>
          Impor dari file M3U (maksimal 1 MB)
          <input
            type="file"
            accept=".m3u,.m3u8,audio/x-mpegurl"
            disabled={busy}
            onChange={(e) => {
              const file = e.target.files?.[0];
              e.target.value = "";
              if (file) void importFile(file);
            }}
          />
        </label>
        {report && (
          <div className="report" role="status">
            <p>
              {report.imported} kanal ditambahkan, {report.skipped.length} baris dilewati.
            </p>
            {report.skipped.length > 0 && (
              <ul>
                {report.skipped.slice(0, 20).map((s) => (
                  <li key={`${s.line}-${s.reason}`}>
                    Baris {s.line}: {s.reason}
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
        {channelForm && (
          <form className="subform" onSubmit={saveChannel}>
            <h2>{channelForm.id ? "Ubah kanal" : "Tambah kanal"}</h2>
            <div className="fields">
              <label>
                Nomor
                <input
                  type="number"
                  min={1}
                  max={9999}
                  required
                  value={channelForm.number}
                  onChange={(e) =>
                    setChannelForm({ ...channelForm, number: Number(e.target.value) })
                  }
                />
              </label>
              <label>
                Nama kanal
                <input
                  required
                  maxLength={120}
                  value={channelForm.name}
                  onChange={(e) => setChannelForm({ ...channelForm, name: e.target.value })}
                />
              </label>
              <label>
                Kategori
                <select
                  value={channelForm.categoryId}
                  onChange={(e) => setChannelForm({ ...channelForm, categoryId: e.target.value })}
                >
                  <option value="">Tanpa kategori</option>
                  {categories.map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Protokol
                <select
                  value={channelForm.protocol}
                  onChange={(e) =>
                    setChannelForm({ ...channelForm, protocol: e.target.value as Protocol })
                  }
                >
                  {Object.entries(PROTOCOLS).map(([value, label]) => (
                    <option key={value} value={value}>
                      {label}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            <label>
              Alamat siaran
              <input
                required
                maxLength={1000}
                placeholder={
                  channelForm.protocol === "udp" ? "udp://@239.0.0.1:1234" : "https://…"
                }
                value={channelForm.streamUrl}
                onChange={(e) => setChannelForm({ ...channelForm, streamUrl: e.target.value })}
              />
            </label>
            <label className="check">
              <input
                type="checkbox"
                checked={channelForm.enabled}
                onChange={(e) => setChannelForm({ ...channelForm, enabled: e.target.checked })}
              />
              Aktif
            </label>
            <div className="actions">
              <button className="button" disabled={busy}>
                Simpan draft
              </button>
              <button type="button" className="link" onClick={() => setChannelForm(null)}>
                Batal
              </button>
            </div>
          </form>
        )}
        {channels.length === 0 ? (
          <p className="muted">Belum ada kanal.</p>
        ) : (
          <table>
            <thead>
              <tr>
                <th>No.</th>
                <th>Nama</th>
                <th>Kategori</th>
                <th>Protokol</th>
                <th>Status</th>
                <th>Tindakan</th>
              </tr>
            </thead>
            <tbody>
              {channels.map((c) => (
                <tr key={c.id}>
                  <td>{c.number}</td>
                  <td title={c.streamUrl}>{c.name}</td>
                  <td>{categoryName(c.categoryId)}</td>
                  <td>{c.protocol.toUpperCase()}</td>
                  <td>{c.enabled ? "Aktif" : "Nonaktif"}</td>
                  <td>
                    {actions(
                      c.id,
                      () =>
                        setChannelForm({
                          id: c.id,
                          categoryId: c.categoryId ?? "",
                          number: c.number,
                          name: c.name,
                          // Logo belum bisa diubah di sini; nilai lama dipertahankan.
                          logoMediaId: c.logo?.id ?? null,
                          streamUrl: c.streamUrl,
                          protocol: c.protocol,
                          enabled: c.enabled,
                        }),
                      () =>
                        void run(() =>
                          api.DELETE("/api/v1/properties/{property_id}/channels/{channel_id}", {
                            params: { path: { ...path, channel_id: c.id } },
                          }),
                        ),
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>
    </>
  );
}
