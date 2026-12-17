import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { Badge, Button, EmptyState, Skeleton } from "@craft-zero/ui";

import { api } from "@shared/index";

import { PageHeader } from "../components/page-header";

/** The marketplace: templates a tenant can install. */
export function MarketplacePage() {
  const queryClient = useQueryClient();
  const [error, setError] = useState<string | null>(null);

  const query = useQuery({
    queryKey: ["marketplace"],
    queryFn: () => api.marketplace(),
  });

  const install = useMutation({
    mutationFn: (id: number) => api.install(id),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["marketplace"] });
      void queryClient.invalidateQueries({ queryKey: ["records"] });
      setError(null);
    },
    onError: (err: Error) => setError(err.message),
  });

  return (
    <div>
      <PageHeader
        title="Marketplace"
        description="Install a template and its records are copied into your tenant."
      />

      {error ? (
        <p className="border-b border-oxide/30 bg-oxide/10 px-4 py-2 text-sm text-oxide">
          {error}
        </p>
      ) : null}

      {query.isPending ? (
        <div className="grid gap-px bg-rule sm:grid-cols-2 lg:grid-cols-3">
          {Array.from({ length: 3 }, (_, index) => (
            <Skeleton key={index} className="h-32 w-full" />
          ))}
        </div>
      ) : query.data && query.data.length > 0 ? (
        <ul className="grid gap-px bg-rule sm:grid-cols-2 lg:grid-cols-3">
          {query.data.map((item) => (
            <li key={item.id} className="flex flex-col gap-2 bg-paper p-4">
              <div className="flex items-start justify-between gap-2">
                <h2 className="font-serif text-base font-semibold text-ink">{item.name}</h2>
                {item.installed ? <Badge tone="moss">installed</Badge> : null}
              </div>
              <p className="flex-1 text-sm text-pencil">
                {item.description ?? "No description."}
              </p>
              <div className="flex items-center justify-between gap-2">
                <span className="font-mono text-[11px] text-pencil">
                  {item.category ?? "general"}
                  {item.price_cents > 0 ? ` · ${item.price_cents / 100}` : ""}
                </span>
                <Button
                  size="sm"
                  variant={item.installed ? "secondary" : "primary"}
                  disabled={item.installed || install.isPending}
                  onClick={() => install.mutate(item.id)}
                >
                  {item.installed ? "Installed" : "Install"}
                </Button>
              </div>
            </li>
          ))}
        </ul>
      ) : (
        <div className="p-4">
          <EmptyState
            title="Nothing published yet"
            description="Marketplace items appear here once they are published on the server."
          />
        </div>
      )}
    </div>
  );
}
