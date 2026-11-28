import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  api,
  errorMessage,
  OFFLINE_MESSAGE,
  roleLabel,
  type Member,
  type Property,
  type Role,
} from "../api/client";
import { Feedback } from "./Feedback";
import { PublishBar } from "./PublishBar";

type Props = { propertyId: string; onChanged: () => Promise<void> };

export function Home({ propertyId, onChanged }: Props) {
  const [property, setProperty] = useState<Property | null>(null);
  const [members, setMembers] = useState<Member[] | null>(null);
  const [name, setName] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    const params = { path: { property_id: propertyId } };
    try {
      const { data, error } = await api.GET("/api/v1/properties/{property_id}", { params });
      if (!data) return setMessage(errorMessage(error));
      setProperty(data);
      setName(data.name);
      if (data.role === "owner" || data.role === "super_admin") {
        const list = await api.GET("/api/v1/properties/{property_id}/users", { params });
        if (list.data) setMembers(list.data);
        else setMessage(errorMessage(list.error));
      }
    } catch {
      setMessage(OFFLINE_MESSAGE);
    }
  }, [propertyId]);

  useEffect(() => {
    void load();
  }, [load]);

  async function rename(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setMessage(null);
    setNotice(null);
    try {
      const { data, error } = await api.PATCH("/api/v1/properties/{property_id}", {
        params: { path: { property_id: propertyId } },
        body: { name },
      });
      if (data) {
        setProperty(data);
        setName(data.name);
        setNotice("Nama properti sudah disimpan.");
        await onChanged();
      } else {
        setMessage(errorMessage(error));
      }
    } catch {
      setMessage(OFFLINE_MESSAGE);
    } finally {
      setBusy(false);
    }
  }

  const alert = <Feedback error={message} onCloseError={() => setMessage(null)} />;

  if (!property) return message ? alert : <p className="muted">Memuat…</p>;

  const canEdit = property.role !== "staff";

  return (
    <>
      <header>
        <h1>{property.name}</h1>
        <p className="muted">
          <span className="capitalize">{property.type}</span> · Zona waktu {property.timezone}
        </p>
      </header>
      {alert}

      {canEdit && <PublishBar propertyId={propertyId} refreshKey={property.name} />}

      {canEdit && (
        <form className="card" onSubmit={rename}>
          <h2>Profil properti</h2>
          <label>
            Nama properti
            <input required maxLength={160} value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <div className="actions">
            <button className="button" disabled={busy || name.trim() === property.name}>
              {busy ? "Menyimpan…" : "Simpan"}
            </button>
            {notice && <span role="status">{notice}</span>}
          </div>
        </form>
      )}

      {members && (
        <section className="card">
          <h2>Pengguna dengan akses</h2>
          <table>
            <thead>
              <tr>
                <th>Email</th>
                <th>Peran</th>
                <th>Cakupan</th>
              </tr>
            </thead>
            <tbody>
              {members.map((m) => (
                <tr key={m.membershipId}>
                  <td>{m.email}</td>
                  <td>{roleLabel[m.role as Role] ?? m.role}</td>
                  <td>{m.organizationWide ? "Seluruh organisasi" : "Properti ini"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}

      {!canEdit && (
        <div className="card">
          <p className="muted">
            Check-in, check-out, dan pengumuman akan tersedia di sini pada tahap berikutnya.
          </p>
        </div>
      )}
    </>
  );
}
