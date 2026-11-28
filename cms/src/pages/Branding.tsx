import { useEffect, useState, type FormEvent } from "react";
import { api, errorMessage, OFFLINE_MESSAGE, type Media, type Template } from "../api/client";
import { ImageField } from "./ImageField";
import { PublishBar } from "./PublishBar";

const COLOR_LABELS = { primary: "Warna utama", accent: "Warna aksen", background: "Warna latar" };
type ColorKey = keyof typeof COLOR_LABELS;

export function Branding({ propertyId }: { propertyId: string }) {
  const [loaded, setLoaded] = useState(false);
  const [template, setTemplate] = useState<Template>("hotel");
  const [colors, setColors] = useState({
    primary: "#17224D",
    accent: "#FF6B4A",
    background: "#F4F5FA",
  });
  const [logo, setLogo] = useState<Media | null>(null);
  const [background, setBackground] = useState<Media | null>(null);
  const [uploading, setUploading] = useState(0);
  const [saving, setSaving] = useState(false);
  const [revision, setRevision] = useState(0);
  const [message, setMessage] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    void (async () => {
      try {
        const { data, error } = await api.GET("/api/v1/properties/{property_id}/theme", {
          params: { path: { property_id: propertyId } },
        });
        if (!current) return;
        if (!data) return setMessage(errorMessage(error));
        if (data.theme) {
          setTemplate(data.theme.layoutTemplate);
          setColors(data.theme.colors);
          setLogo(data.theme.logo ?? null);
          setBackground(data.theme.background ?? null);
        }
        setLoaded(true);
      } catch {
        if (current) setMessage(OFFLINE_MESSAGE);
      }
    })();
    return () => {
      current = false;
    };
  }, [propertyId]);

  async function save(event: FormEvent) {
    event.preventDefault();
    setSaving(true);
    setMessage(null);
    setNotice(null);
    try {
      const { error, response } = await api.PUT("/api/v1/properties/{property_id}/theme", {
        params: { path: { property_id: propertyId } },
        body: {
          layoutTemplate: template,
          colors,
          logoMediaId: logo?.id ?? null,
          backgroundMediaId: background?.id ?? null,
        },
      });
      if (response.ok) {
        setNotice("Branding tersimpan sebagai draft. Terbitkan agar tampil di TV.");
        setRevision((n) => n + 1);
      } else {
        setMessage(errorMessage(error));
      }
    } catch {
      setMessage(OFFLINE_MESSAGE);
    } finally {
      setSaving(false);
    }
  }

  const busy = (value: boolean) => setUploading((n) => n + (value ? 1 : -1));

  return (
    <>
      <header>
        <h1>Branding</h1>
        <p className="muted">Tampilan TV mengikuti brand properti Anda.</p>
      </header>
      <PublishBar propertyId={propertyId} refreshKey={String(revision)} />
      {message && (
        <p className="alert" role="alert">
          {message}
        </p>
      )}
      {notice && (
        <p className="notice" role="status">
          {notice}
        </p>
      )}
      {loaded && (
        <form className="card" onSubmit={save}>
          <label>
            Template tata letak
            <select value={template} onChange={(e) => setTemplate(e.target.value as Template)}>
              <option value="hotel">Hotel</option>
              <option value="villa">Villa</option>
            </select>
          </label>
          <div className="fields">
            {(Object.keys(COLOR_LABELS) as ColorKey[]).map((key) => (
              <label key={key}>
                {COLOR_LABELS[key]}
                <input
                  type="color"
                  value={colors[key].toLowerCase()}
                  onChange={(e) => setColors({ ...colors, [key]: e.target.value.toUpperCase() })}
                />
                <span className="muted">{colors[key]}</span>
              </label>
            ))}
          </div>
          <ImageField
            label="Logo"
            propertyId={propertyId}
            value={logo}
            onChange={setLogo}
            onBusy={busy}
          />
          <ImageField
            label="Gambar latar"
            propertyId={propertyId}
            value={background}
            onChange={setBackground}
            onBusy={busy}
          />
          <div>
            <button className="button" disabled={saving || uploading > 0}>
              {saving ? "Menyimpan…" : "Simpan draft"}
            </button>
          </div>
        </form>
      )}
    </>
  );
}
