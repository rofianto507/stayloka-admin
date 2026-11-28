import { useState } from "react";
import { uploadImage, type Media } from "../api/client";

type Props = {
  label: string;
  propertyId: string;
  value: Media | null;
  onChange: (media: Media | null) => void;
  onBusy: (busy: boolean) => void;
};

/** Gambar langsung diunggah; baru dipakai setelah form disimpan. */
export function ImageField({ label, propertyId, value, onChange, onBusy }: Props) {
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  async function pick(file: File) {
    setBusy(true);
    onBusy(true);
    setMessage(null);
    try {
      const result = await uploadImage(propertyId, file);
      if ("media" in result) onChange(result.media);
      else setMessage(result.error);
    } finally {
      setBusy(false);
      onBusy(false);
    }
  }

  return (
    <div className="image-field">
      <label>
        {label}
        <input
          type="file"
          accept="image/png,image/jpeg,image/webp"
          disabled={busy}
          onChange={(e) => {
            const file = e.target.files?.[0];
            e.target.value = "";
            if (file) void pick(file);
          }}
        />
      </label>
      <p className="muted">PNG, JPG, atau WebP. Maksimal 5 MB dan 4096 × 4096 piksel.</p>
      {busy && <p role="status">Mengunggah…</p>}
      {message && (
        <p className="alert" role="alert">
          {message}
        </p>
      )}
      {value && (
        <div className="actions">
          <img className="preview" src={value.url} alt={`Pratinjau ${label}`} />
          <span className="muted">
            {value.width} × {value.height}
          </span>
          <button type="button" className="link" onClick={() => onChange(null)}>
            Lepas gambar
          </button>
        </div>
      )}
    </div>
  );
}
