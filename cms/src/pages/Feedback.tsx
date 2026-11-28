import { useEffect } from "react";

const NOTICE_MS = 6000;

type Props = {
  error?: string | null;
  notice?: string | null;
  onCloseError?: () => void;
  onCloseNotice?: () => void;
};

/**
 * Pesan hasil aksi di pojok layar, supaya terlihat dari posisi gulir mana pun.
 * Pesan berhasil hilang sendiri; pesan gagal tetap sampai ditutup.
 */
export function Feedback({ error, notice, onCloseError, onCloseNotice }: Props) {
  useEffect(() => {
    if (!notice || !onCloseNotice) return;
    const timer = window.setTimeout(onCloseNotice, NOTICE_MS);
    return () => window.clearTimeout(timer);
    // onCloseNotice sengaja tidak dipantau agar hitungan tidak diulang tiap render.
  }, [notice]);

  return (
    <div className="toasts">
      {error && (
        <div className="toast toast--error" role="alert">
          <span>{error}</span>
          {onCloseError && (
            <button type="button" className="link" onClick={onCloseError}>
              Tutup
            </button>
          )}
        </div>
      )}
      {notice && (
        <div className="toast" role="status">
          <span>{notice}</span>
          {onCloseNotice && (
            <button type="button" className="link" onClick={onCloseNotice}>
              Tutup
            </button>
          )}
        </div>
      )}
    </div>
  );
}
