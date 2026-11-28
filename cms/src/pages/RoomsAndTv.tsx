import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  api,
  errorMessage,
  OFFLINE_MESSAGE,
  type Device,
  type Role,
  type Room,
} from "../api/client";
import { Feedback } from "./Feedback";

const REFRESH_MS = 15_000;

type Props = { propertyId: string; role: Role };

export function RoomsAndTv({ propertyId, role }: Props) {
  const [rooms, setRooms] = useState<Room[] | null>(null);
  const [devices, setDevices] = useState<Device[]>([]);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [number, setNumber] = useState("");
  const [name, setName] = useState("");
  const [editing, setEditing] = useState<Room | null>(null);
  const [code, setCode] = useState("");
  const [roomId, setRoomId] = useState("");
  const [revoking, setRevoking] = useState<string | null>(null);

  const canManage = role !== "staff";

  const load = useCallback(async () => {
    const params = { path: { property_id: propertyId } };
    try {
      const [roomList, deviceList] = await Promise.all([
        api.GET("/api/v1/properties/{property_id}/rooms", { params }),
        api.GET("/api/v1/properties/{property_id}/devices", { params }),
      ]);
      if (!roomList.data) return setLoadError(errorMessage(roomList.error));
      if (!deviceList.data) return setLoadError(errorMessage(deviceList.error));
      setRooms(roomList.data);
      setDevices(deviceList.data);
      setLoadError(null);
    } catch {
      setLoadError(OFFLINE_MESSAGE);
    }
  }, [propertyId]);

  // Status online dibaca berkala.
  useEffect(() => {
    void load();
    const timer = window.setInterval(() => void load(), REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [load]);

  /** Menjalankan satu aksi; `action` mengembalikan error API bila gagal. */
  async function run(action: () => Promise<unknown>, success: string) {
    setBusy(true);
    setMessage(null);
    setNotice(null);
    try {
      const error = await action();
      if (error) setMessage(errorMessage(error));
      else setNotice(success);
      await load();
      return !error;
    } catch {
      setMessage(OFFLINE_MESSAGE);
      return false;
    } finally {
      setBusy(false);
    }
  }

  async function saveRoom(event: FormEvent) {
    event.preventDefault();
    const body = { number, name };
    const ok = await run(
      async () => {
        if (editing) {
          const { error } = await api.PATCH("/api/v1/properties/{property_id}/rooms/{room_id}", {
            params: { path: { property_id: propertyId, room_id: editing.id } },
            body,
          });
          return error;
        }
        const { error } = await api.POST("/api/v1/properties/{property_id}/rooms", {
          params: { path: { property_id: propertyId } },
          body,
        });
        return error;
      },
      editing ? "Kamar sudah diperbarui." : "Kamar sudah ditambahkan.",
    );
    if (ok) stopEditing();
  }

  function startEditing(room: Room) {
    setEditing(room);
    setNumber(room.number);
    setName(room.name);
  }

  function stopEditing() {
    setEditing(null);
    setNumber("");
    setName("");
  }

  async function claim(event: FormEvent) {
    event.preventDefault();
    const ok = await run(async () => {
      const { error } = await api.POST("/api/v1/properties/{property_id}/devices/claim", {
        params: { path: { property_id: propertyId } },
        body: { code, roomId },
      });
      return error;
    }, "TV sudah terhubung. Konten properti Anda siap tampil.");
    if (ok) setCode("");
  }

  async function revoke(deviceId: string) {
    await run(async () => {
      const { error } = await api.POST(
        "/api/v1/properties/{property_id}/devices/{device_id}/revoke",
        { params: { path: { property_id: propertyId, device_id: deviceId } } },
      );
      return error;
    }, "TV sudah dicabut.");
    setRevoking(null);
  }

  const activeDevices = devices.filter((d) => d.status === "active");

  return (
    <>
      <header>
        <h1>Kamar &amp; TV</h1>
      </header>
      <Feedback
        error={message ?? loadError}
        notice={notice}
        onCloseError={message ? () => setMessage(null) : undefined}
        onCloseNotice={() => setNotice(null)}
      />

      {canManage && (
        <form className="card" onSubmit={claim}>
          <h2>Hubungkan TV</h2>
          <p className="muted">Masukkan kode 6 angka yang tampil di layar TV.</p>
          <div className="fields">
            <label>
              Kode TV
              <input
                inputMode="numeric"
                pattern="[0-9]{6}"
                maxLength={6}
                required
                value={code}
                onChange={(e) => setCode(e.target.value.replace(/\D/g, ""))}
              />
            </label>
            <label>
              Kamar
              <select required value={roomId} onChange={(e) => setRoomId(e.target.value)}>
                <option value="">Pilih kamar</option>
                {rooms?.map((r) => (
                  <option key={r.id} value={r.id}>
                    {r.number} · {r.name}
                  </option>
                ))}
              </select>
            </label>
            <button className="button" disabled={busy || code.length !== 6 || !roomId}>
              Hubungkan
            </button>
          </div>
        </form>
      )}

      <section className="card">
        <h2>TV terhubung</h2>
        {activeDevices.length === 0 ? (
          <p className="muted">Belum ada TV yang terhubung.</p>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Kamar</th>
                <th>Perangkat</th>
                <th>Status</th>
                <th>Terakhir terlihat</th>
                {canManage && <th>Tindakan</th>}
              </tr>
            </thead>
            <tbody>
              {activeDevices.map((d) => (
                <tr key={d.id}>
                  <td>{d.roomNumber}</td>
                  <td>
                    {d.brand} {d.model}
                    {d.supportStatus === "untested" && <small className="muted"> Belum diuji</small>}
                  </td>
                  <td>
                    <strong className={d.online ? undefined : "offline"}>
                      {d.online ? "Online" : "Offline"}
                    </strong>
                  </td>
                  <td>
                    {d.lastSeenAt
                      ? new Date(d.lastSeenAt).toLocaleString("id-ID")
                      : "Belum pernah"}
                  </td>
                  {canManage && (
                    <td>
                      {revoking === d.id ? (
                        <span className="actions">
                          <button
                            className="button"
                            disabled={busy}
                            onClick={() => void revoke(d.id)}
                          >
                            Ya, cabut
                          </button>
                          <button className="link" onClick={() => setRevoking(null)}>
                            Batal
                          </button>
                        </span>
                      ) : (
                        <button className="link" onClick={() => setRevoking(d.id)}>
                          Cabut
                        </button>
                      )}
                    </td>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      <section className="card">
        <h2>Daftar kamar</h2>
        {rooms === null ? (
          <p className="muted">Memuat…</p>
        ) : rooms.length === 0 ? (
          <p className="muted">Belum ada kamar. Tambahkan kamar sebelum menghubungkan TV.</p>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Nomor</th>
                <th>Nama</th>
                <th>Jumlah TV</th>
                {canManage && <th>Tindakan</th>}
              </tr>
            </thead>
            <tbody>
              {rooms.map((r) => (
                <tr key={r.id}>
                  <td>{r.number}</td>
                  <td>{r.name}</td>
                  <td>{r.deviceCount}</td>
                  {canManage && (
                    <td>
                      <button className="link" onClick={() => startEditing(r)}>
                        Ubah
                      </button>
                    </td>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      {canManage && (
        <form className="card" onSubmit={saveRoom}>
          <h2>{editing ? `Ubah kamar ${editing.number}` : "Tambah kamar"}</h2>
          <div className="fields">
            <label>
              Nomor
              <input
                required
                maxLength={20}
                value={number}
                onChange={(e) => setNumber(e.target.value)}
              />
            </label>
            <label>
              Nama
              <input required maxLength={120} value={name} onChange={(e) => setName(e.target.value)} />
            </label>
            <span className="actions">
              <button className="button" disabled={busy}>
                {editing ? "Simpan" : "Tambah"}
              </button>
              {editing && (
                <button type="button" className="link" onClick={stopEditing}>
                  Batal
                </button>
              )}
            </span>
          </div>
        </form>
      )}
    </>
  );
}
