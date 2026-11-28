import { useState, type FormEvent } from "react";
import { api, errorMessage, OFFLINE_MESSAGE } from "../api/client";
import { Logo } from "../Logo";

export function Login({ onSignedIn }: { onSignedIn: () => Promise<void> }) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setMessage(null);
    try {
      const { error, response } = await api.POST("/api/v1/auth/login", {
        body: { email, password },
      });
      if (response.ok) await onSignedIn();
      else setMessage(errorMessage(error));
    } catch {
      setMessage(OFFLINE_MESSAGE);
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="login">
      <section className="login__brand">
        <Logo onDark />
        <h1>Sambut tamu di setiap layar.</h1>
        <p>
          Platform TV untuk hotel dan villa. Setiap properti menyambut tamu dengan brand-nya
          sendiri.
        </p>
      </section>
      <section className="login__panel">
        <form className="card" onSubmit={submit}>
          <h2>Masuk ke Stayloka Console</h2>
          <label>
            Email
            <input
              type="email"
              autoComplete="username"
              required
              value={email}
              onChange={(e) => setEmail(e.target.value)}
            />
          </label>
          <label>
            Kata sandi
            <input
              type="password"
              autoComplete="current-password"
              required
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
          </label>
          {message && (
            <p className="alert" role="alert">
              {message}
            </p>
          )}
          <button className="button" disabled={busy}>
            {busy ? "Memproses…" : "Masuk"}
          </button>
        </form>
      </section>
    </main>
  );
}
