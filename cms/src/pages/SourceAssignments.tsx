import { useState } from "react";
import type {
  Assignment,
  AssignmentRequest,
  AssignmentScope,
  DeviceProfile,
  Room,
  Source,
} from "../api/client";

const SCOPES: Record<AssignmentScope, string> = {
  property: "Default semua TV",
  profile: "Per model TV",
  room: "Per kamar",
};

type Props = {
  sources: Source[];
  assignments: Assignment[];
  rooms: Room[];
  profiles: DeviceProfile[];
  busy: boolean;
  onSave: (body: AssignmentRequest) => Promise<boolean>;
};

/** Prioritas di TV: kamar, lalu model TV, lalu default properti. */
export function SourceAssignments({ sources, assignments, rooms, profiles, busy, onSave }: Props) {
  const [scope, setScope] = useState<AssignmentScope>("property");
  const [targetId, setTargetId] = useState("");
  // null = belum diubah, tampilkan yang tersimpan.
  const [draft, setDraft] = useState<string[] | null>(null);

  const ready = scope === "property" || targetId !== "";
  const saved =
    assignments.find(
      (a) =>
        a.scope === scope &&
        (scope === "property" ||
          (scope === "room" ? a.roomId === targetId : a.deviceProfileId === targetId)),
    )?.tvSourceIds ?? [];
  const selected = draft ?? saved;
  const changed = draft !== null && draft.join() !== saved.join();
  const name = (id: string) => sources.find((s) => s.id === id);
  const available = sources.filter((s) => !selected.includes(s.id));

  function move(index: number, step: number) {
    const next = [...selected];
    [next[index], next[index + step]] = [next[index + step], next[index]];
    setDraft(next);
  }

  async function save() {
    const ok = await onSave({
      scope,
      roomId: scope === "room" ? targetId : null,
      deviceProfileId: scope === "profile" ? targetId : null,
      tvSourceIds: selected,
    });
    if (ok) setDraft(null);
  }

  const empty = {
    property: "Belum ada daftar default. TV tidak menampilkan sumber siaran.",
    profile: "Kosong: model TV ini memakai daftar default.",
    room: "Kosong: kamar ini mengikuti daftar model TV atau default.",
  }[scope];

  return (
    <section className="card">
      <h2>Penugasan sumber</h2>
      <p className="muted">
        TV memakai daftar kamar bila ada, lalu daftar model TV, lalu default. Daftar kamar langsung
        berlaku; dua lainnya perlu diterbitkan. Sumber baru juga perlu diterbitkan dulu.
      </p>
      <div className="fields">
        <label>
          Berlaku untuk
          <select
            value={scope}
            onChange={(e) => {
              setScope(e.target.value as AssignmentScope);
              setTargetId("");
              setDraft(null);
            }}
          >
            {Object.entries(SCOPES).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </label>
        {scope !== "property" && (
          <label>
            {scope === "room" ? "Kamar" : "Model TV"}
            <select
              value={targetId}
              onChange={(e) => {
                setTargetId(e.target.value);
                setDraft(null);
              }}
            >
              <option value="">Pilih…</option>
              {scope === "room"
                ? rooms.map((r) => (
                    <option key={r.id} value={r.id}>
                      {r.number} · {r.name}
                    </option>
                  ))
                : profiles.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.brand} {p.model}
                      {p.supportStatus === "untested" ? " (belum diuji)" : ""}
                    </option>
                  ))}
            </select>
          </label>
        )}
      </div>
      {scope === "profile" && profiles.length === 0 && (
        <p className="muted">Model TV muncul di sini setelah ada TV yang dihubungkan.</p>
      )}

      {ready && (
        <>
          {selected.length === 0 ? (
            <p className="muted">{empty}</p>
          ) : (
            <ol className="source-list">
              {selected.map((id, index) => (
                <li key={id}>
                  <span>
                    {name(id)?.label}
                    {name(id)?.enabled === false && <small className="muted"> (nonaktif)</small>}
                  </span>
                  <span className="actions">
                    <button
                      type="button"
                      className="link"
                      disabled={index === 0}
                      onClick={() => move(index, -1)}
                    >
                      Naik
                    </button>
                    <button
                      type="button"
                      className="link"
                      disabled={index === selected.length - 1}
                      onClick={() => move(index, 1)}
                    >
                      Turun
                    </button>
                    <button
                      type="button"
                      className="link"
                      onClick={() => setDraft(selected.filter((other) => other !== id))}
                    >
                      Lepas
                    </button>
                  </span>
                </li>
              ))}
            </ol>
          )}
          <div className="fields">
            <label>
              Tambahkan sumber ke daftar
              <select
                value=""
                disabled={available.length === 0}
                onChange={(e) => e.target.value && setDraft([...selected, e.target.value])}
              >
                <option value="">
                  {available.length ? "Pilih sumber…" : "Tidak ada sumber lain"}
                </option>
                {available.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.label}
                  </option>
                ))}
              </select>
            </label>
            <button
              type="button"
              className="button"
              disabled={busy || !changed}
              onClick={() => void save()}
            >
              Simpan penugasan
            </button>
          </div>
        </>
      )}
    </section>
  );
}
