import { useCallback, useEffect, useState } from "react";
import { api, errorMessage, OFFLINE_MESSAGE, type PublishStatus } from "../api/client";

/** `refreshKey` diganti setiap kali draft berubah, agar status dibaca ulang. */
export function PublishBar({ propertyId, refreshKey }: { propertyId: string; refreshKey: string }) {
  const [status, setStatus] = useState<PublishStatus | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [showHistory, setShowHistory] = useState(false);
  const [confirming, setConfirming] = useState<number | null>(null);

  const load = useCallback(async () => {
    try {
      const { data, error } = await api.GET("/api/v1/properties/{property_id}/publish-versions", {
        params: { path: { property_id: propertyId } },
      });
      if (data) setStatus(data);
      else setMessage(errorMessage(error));
    } catch {
      setMessage(OFFLINE_MESSAGE);
    }
  }, [propertyId]);

  useEffect(() => {
    void load();
  }, [load, refreshKey]);

  async function publish() {
    setBusy(true);
    setMessage(null);
    try {
      const { data, error } = await api.POST("/api/v1/properties/{property_id}/publish", {
        params: { path: { property_id: propertyId } },
      });
      if (data) await load();
      else setMessage(errorMessage(error));
    } catch {
      setMessage(OFFLINE_MESSAGE);
    } finally {
      setBusy(false);
    }
  }

  async function republish(versionNo: number) {
    setBusy(true);
    setMessage(null);
    try {
      const { data, error } = await api.POST(
        "/api/v1/properties/{property_id}/publish-versions/{version_no}/republish",
        { params: { path: { property_id: propertyId, version_no: versionNo } } },
      );
      if (data) await load();
      else setMessage(errorMessage(error));
    } catch {
      setMessage(OFFLINE_MESSAGE);
    } finally {
      setBusy(false);
      setConfirming(null);
    }
  }

  const latest = status?.versions[0];

  return (
    <section className="card publish">
      <div>
        <h2>
          {!status
            ? "Memuat status terbit…"
            : status.hasUnpublishedChanges
              ? "Ada perubahan yang belum terbit"
              : "TV memakai data terbaru"}
        </h2>
        {latest && (
          <p className="muted">
            Versi {latest.versionNo}, diterbitkan{" "}
            {new Date(latest.publishedAt).toLocaleString("id-ID")} oleh {latest.publishedBy}
          </p>
        )}
        {status && !latest && <p className="muted">Belum pernah diterbitkan.</p>}
        {status && status.versions.length > 1 && (
          <button type="button" className="link" onClick={() => setShowHistory((v) => !v)}>
            {showHistory ? "Tutup riwayat" : "Lihat riwayat"}
          </button>
        )}
        {message && (
          <p className="alert" role="alert">
            {message}
          </p>
        )}
      </div>
      <button className="button" disabled={busy || !status} onClick={() => void publish()}>
        {busy ? "Menerbitkan…" : "Terbitkan ke TV"}
      </button>
      {showHistory && status && (
        <div className="history">
          <p className="muted">
            Menerbitkan versi lama membuat versi baru untuk TV. Draft Anda tidak berubah.
          </p>
          <table>
            <thead>
              <tr>
                <th>Versi</th>
                <th>Diterbitkan</th>
                <th>Oleh</th>
                <th>Tindakan</th>
              </tr>
            </thead>
            <tbody>
              {status.versions.map((v) => (
                <tr key={v.versionNo}>
                  <td>{v.versionNo}</td>
                  <td>{new Date(v.publishedAt).toLocaleString("id-ID")}</td>
                  <td>{v.publishedBy}</td>
                  <td>
                    {v.versionNo === status.currentPublishNo ? (
                      "Sedang tayang"
                    ) : confirming === v.versionNo ? (
                      <span className="actions">
                        <button
                          type="button"
                          className="button"
                          disabled={busy}
                          onClick={() => void republish(v.versionNo)}
                        >
                          Ya, tayangkan versi {v.versionNo}
                        </button>
                        <button type="button" className="link" onClick={() => setConfirming(null)}>
                          Batal
                        </button>
                      </span>
                    ) : (
                      <button
                        type="button"
                        className="link"
                        onClick={() => setConfirming(v.versionNo)}
                      >
                        Terbitkan ulang
                      </button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}
