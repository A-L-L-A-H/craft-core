import { useNavigate } from "@tanstack/react-router";
import { useState } from "react";

import { Button, Input, Label } from "@craft-zero/ui";

import { api } from "@shared/client";

import { useSession } from "../lib/session";
import { PageHeader } from "../components/page-header";

/**
 * The onboarding wizard.
 *
 * It creates the tenant and the first workspace in one step; the server
 * returns a token scoped to the new tenant.
 */
export function OnboardingPage() {
  const { refresh } = useSession();
  const navigate = useNavigate();
  const [tenantName, setTenantName] = useState("");
  const [workspaceName, setWorkspaceName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState(false);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    setError(null);
    setPending(true);

    try {
      await api.startOnboarding({
        tenant_name: tenantName,
        workspace_name: workspaceName || undefined,
      });
      await refresh();
      await navigate({ to: "/" });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not start onboarding");
    } finally {
      setPending(false);
    }
  };

  return (
    <div>
      <PageHeader
        title="Set up your workspace"
        description="Two steps: name your organisation, then we create the first workspace and a starter project."
      />

      <div className="max-w-lg p-4">
        <form onSubmit={submit} className="flex flex-col gap-4">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="tenant">Organisation name</Label>
            <Input
              id="tenant"
              required
              placeholder="Acme Corp"
              value={tenantName}
              onChange={(event) => setTenantName(event.target.value)}
            />
          </div>

          <div className="flex flex-col gap-1.5">
            <Label htmlFor="workspace">First workspace</Label>
            <Input
              id="workspace"
              placeholder="My Workspace"
              value={workspaceName}
              onChange={(event) => setWorkspaceName(event.target.value)}
            />
            <p className="text-xs text-pencil">Leave this empty to use “My Workspace”.</p>
          </div>

          {error ? (
            <p className="rounded-sm border border-oxide/30 bg-oxide/10 px-3 py-2 text-sm text-oxide">
              {error}
            </p>
          ) : null}

          <Button type="submit" disabled={pending}>
            {pending ? "Setting up…" : "Create workspace"}
          </Button>
        </form>
      </div>
    </div>
  );
}
