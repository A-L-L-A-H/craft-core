import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { ArrowRight } from "lucide-react";

import { Badge, Skeleton } from "@craft-zero/ui";

import { api } from "@shared/index";

import { PageHeader } from "../components/page-header";
import { useSession } from "../lib/session";

/**
 * The dashboard.
 *
 * Counts come from the server, so the numbers reflect the tenant the session
 * is scoped to. Below them sits the newest work, which is what someone
 * opening this app actually wants to see.
 */
export function DashboardPage() {
  const { user } = useSession();
  const summary = useQuery({
    queryKey: ["dashboard"],
    queryFn: () => api.dashboard(),
  });
  const tasks = useQuery({
    queryKey: ["records", "tasks"],
    queryFn: () => api.list("tasks", { per_page: 8 }),
  });

  const hasTenant = user?.tenant_id !== null && user?.tenant_id !== undefined;

  if (!hasTenant) {
    return (
      <div>
        <PageHeader
          title={`Welcome, ${user?.name ?? "there"}`}
          description="Set up your organisation to start tracking work."
        />
        <div className="p-4">
          <Link
            to="/onboarding"
            className="inline-flex h-9 items-center gap-2 rounded-sm bg-pine px-3.5 text-sm font-medium text-paper transition-colors hover:bg-pine-strong"
          >
            Set up your workspace
            <ArrowRight className="size-4" />
          </Link>
        </div>
      </div>
    );
  }

  return (
    <div>
      <PageHeader
        title={`Good to see you, ${user?.name ?? "there"}`}
        description="Everything below is scoped to your tenant."
      />

      <div className="grid gap-px bg-rule lg:grid-cols-[minmax(0,1fr)_minmax(0,22rem)]">
        <section className="bg-paper">
          <h2 className="border-b border-rule px-4 py-3 font-serif text-base font-semibold text-ink">
            Recent tasks
          </h2>

          {tasks.isPending ? (
            <div className="space-y-2 p-4">
              {Array.from({ length: 4 }, (_, index) => (
                <Skeleton key={index} className="h-8 w-full" />
              ))}
            </div>
          ) : tasks.data && tasks.data.data.length > 0 ? (
            <ul className="divide-y divide-rule">
              {tasks.data.data.map((task) => (
                <li
                  key={task.id}
                  className="flex items-center gap-3 px-4 py-2.5 transition-colors hover:bg-desk/50"
                >
                  <span className="min-w-0 flex-1 truncate text-sm text-ink">
                    {String(task.title ?? "Untitled")}
                  </span>
                  {typeof task.status === "string" ? (
                    <Badge tone={toneFor(task.status)}>
                      {task.status.replace(/_/g, " ")}
                    </Badge>
                  ) : null}
                  <span className="hidden font-mono text-[11px] text-pencil sm:inline">
                    {String(task.id).padStart(4, "0")}
                  </span>
                </li>
              ))}
            </ul>
          ) : (
            <div className="px-4 py-8">
              <p className="font-serif text-base font-semibold text-ink">No tasks yet</p>
              <p className="mt-1 text-sm text-pencil">
                Add your first task and it will show up here.
              </p>
              <Link
                to="/c/$collection"
                params={{ collection: "tasks" }}
                className="mt-3 inline-flex h-8 items-center gap-1.5 rounded-sm border border-rule bg-paper px-3 text-sm text-ink transition-colors hover:bg-desk"
              >
                Open tasks
                <ArrowRight className="size-3.5" />
              </Link>
            </div>
          )}
        </section>

        <section className="bg-paper">
          <h2 className="border-b border-rule px-4 py-3 font-serif text-base font-semibold text-ink">
            Breakdown
          </h2>

          <div className="divide-y divide-rule">
            <Group label="Tasks" counts={summary.data?.tasks} />
            <Group label="Tickets" counts={summary.data?.tickets} />
            <Group label="Issues" counts={summary.data?.issues} />
          </div>

          <div className="divide-y divide-rule border-t border-rule">
            <Plain label="Projects" value={summary.data?.projects} />
            <Plain label="Workspaces" value={summary.data?.workspaces} />
            <Plain label="Teams" value={summary.data?.teams} />
          </div>
        </section>
      </div>
    </div>
  );
}

/** A group of status counts. */
function Group({
  label,
  counts,
}: {
  label: string;
  counts?: { label: string; count: number }[];
}) {
  return (
    <div className="px-4 py-3">
      <p className="font-mono text-[11px] text-pencil">{label}</p>
      {counts === undefined ? (
        <Skeleton className="mt-2 h-6 w-32" />
      ) : counts.length === 0 ? (
        <p className="mt-1 font-serif text-xl font-semibold text-ink">0</p>
      ) : (
        <ul className="mt-1.5 flex flex-wrap gap-x-4 gap-y-1">
          {counts.map((entry) => (
            <li key={entry.label} className="flex items-baseline gap-1.5">
              <span className="font-serif text-xl font-semibold tabular-nums text-ink">
                {entry.count}
              </span>
              <span className="text-xs text-pencil">{entry.label.replace(/_/g, " ")}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** A single count. */
function Plain({ label, value }: { label: string; value?: number }) {
  return (
    <div className="flex items-baseline justify-between px-4 py-2">
      <span className="text-sm text-graphite">{label}</span>
      <span className="font-mono text-sm tabular-nums text-ink">
        {value === undefined ? "—" : value}
      </span>
    </div>
  );
}

/** The tone of a status chip. */
function toneFor(value: string): "neutral" | "pine" | "moss" | "amber" | "oxide" {
  const v = value.toLowerCase();
  if (["done", "closed", "resolved", "active", "published", "completed"].includes(v)) {
    return "moss";
  }
  if (["in_progress", "doing", "open", "review"].includes(v)) return "amber";
  if (["blocked", "cancelled", "canceled", "failed", "overdue"].includes(v)) return "oxide";
  if (["todo", "planned", "draft"].includes(v)) return "pine";
  return "neutral";
}
