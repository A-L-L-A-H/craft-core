import { Link } from "@tanstack/react-router";

/** The page for an unknown route. */
export function NotFoundPage() {
  return (
    <div className="flex min-h-screen flex-col items-center justify-center gap-3 bg-desk px-4 text-center">
      <p className="font-mono text-sm text-pencil">404</p>
      <h1 className="font-serif text-2xl font-semibold text-ink">That page does not exist</h1>
      <p className="max-w-sm text-sm text-pencil">
        The link may be out of date. The dashboard lists everything you can reach.
      </p>
      <Link
        to="/"
        className="mt-2 inline-flex h-9 items-center rounded-sm bg-pine px-3.5 text-sm font-medium text-paper transition-colors hover:bg-pine-strong"
      >
        Go to the dashboard
      </Link>
    </div>
  );
}
