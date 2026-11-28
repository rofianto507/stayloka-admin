import { useCallback, useEffect, useState } from "react";
import { api, errorMessage, OFFLINE_MESSAGE, type Me } from "./api/client";
import { Console } from "./pages/Console";
import { Login } from "./pages/Login";

type Session =
  | { state: "loading" }
  | { state: "anonymous" }
  | { state: "error"; message: string }
  | { state: "ready"; me: Me };

export function App() {
  const [session, setSession] = useState<Session>({ state: "loading" });

  const refresh = useCallback(async () => {
    try {
      const { data, error, response } = await api.GET("/api/v1/me");
      if (data) setSession({ state: "ready", me: data });
      else if (response.status === 401) setSession({ state: "anonymous" });
      else setSession({ state: "error", message: errorMessage(error) });
    } catch {
      setSession({ state: "error", message: OFFLINE_MESSAGE });
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  switch (session.state) {
    case "loading":
      return <p className="center muted">Memuat…</p>;
    case "error":
      return (
        <div className="center">
          <p role="alert">{session.message}</p>
          <button className="button" onClick={() => void refresh()}>
            Coba lagi
          </button>
        </div>
      );
    case "anonymous":
      return <Login onSignedIn={refresh} />;
    case "ready":
      return (
        <Console
          me={session.me}
          onChanged={refresh}
          onSignedOut={() => setSession({ state: "anonymous" })}
        />
      );
  }
}
