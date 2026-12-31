import { buttonVariants } from "@/components/ui/button";
import { FilmBox } from "../filmboxes/FilmBox";

export function Login() {
  return (
    <main className="login">
      <div className="login-boxes">
        {["Ilford HP5", "Kodak Gold", "Kentmere 100"].map((name) => (
          <FilmBox key={name} film={{ name }} />
        ))}
      </div>
      <h1>Darkroom</h1>
      <p className="muted">Film photography tracker.</p>
      <a className={buttonVariants({ size: "lg" })} href="/api/auth/login">
        Sign in with Google
      </a>
    </main>
  );
}
