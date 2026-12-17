import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";

import { Button } from "@craft-zero/ui";

import { api } from "@shared/client";

import { PageHeader } from "../components/page-header";
import { useSession } from "../lib/session";
import { useSchema } from "../lib/use-schema";

/** Settings: the session, the schema and the way out. */
export function SettingsPage() {
  const { user, signOut } = useSession();
  const navigate = useNavigate();
  const schema = useSchema();
  const onboarding = useQuery({
    queryKey: ["onboarding"],
    queryFn: () => api.onboardingState(),
  });

  return (
    <div>
      <PageHeader title="Settings" description="Your session and the collections you can use." />

      <div className="grid gap-px bg-rule lg:grid-cols-2">
        <section className="bg-paper p-4">
          <h2 className="font-serif text-base font-semibold text-ink">Session</h2>
          <dl className="mt-3 grid gap-x-6 gap-y-2 sm:grid-cols-[minmax(0,8rem)_1fr]">
            <dt className="font-mono text-[11px] tracking-wide text-pencil">Name</dt>
            <dd className="text-sm text-ink">{user?.name ?? "—"}</dd>
            <dt className="font-mono text-[11px] tracking-wide text-pencil">Email</dt>
            <dd className="text-sm text-ink">{user?.email ?? "—"}</dd>
            <dt className="font-mono text-[11px] tracking-wide text-pencil">Tenant</dt>
            <dd className="font-mono text-sm text-ink">{user?.tenant_id ?? "none"}</dd>
            <dt className="font-mono text-[11px] tracking-wide text-pencil">Team</dt>
            <dd className="font-mono text-sm text-ink">{user?.team_id ?? "none"}</dd>
            <dt className="font-mono text-[11px] tracking-wide text-pencil">Onboarding</dt>
            <dd className="text-sm text-ink">{onboarding.data?.step ?? "—"}</dd>
          </dl>

          <div className="mt-4 flex gap-2">
            <Button variant="secondary" onClick={() => void navigate({ to: "/onboarding" })}>
              Run setup again
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                signOut();
                void navigate({ to: "/sign-in" });
              }}
            >
              Sign out
            </Button>
          </div>
        </section>

        <section className="bg-paper p-4">
          <h2 className="font-serif text-base font-semibold text-ink">Collections</h2>
          <p className="mt-1 text-sm text-pencil">
            These come from the server registry. Adding one there adds it here.
          </p>
          <ul className="mt-3 divide-y divide-rule border-y border-rule">
            {(schema.data ?? []).map((collection) => (
              <li
                key={collection.name}
                className="flex items-baseline justify-between gap-3 py-1.5"
              >
                <span className="font-mono text-sm text-ink">{collection.name}</span>
                <span className="font-mono text-[11px] tracking-wide text-pencil">
                  {collection.fields.length} fields ·{" "}
                  {collection.tenant_scoped ? "tenant" : "public"}
                </span>
              </li>
            ))}
          </ul>
        </section>
      </div>
    </div>
  );
}
