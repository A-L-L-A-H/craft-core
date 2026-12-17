import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Inbox as InboxIcon } from "lucide-react";

import { Badge, EmptyState, Skeleton } from "@craft-zero/ui";

import { api } from "@shared/index";

import { PageHeader } from "../components/page-header";
import { useSession } from "../lib/session";

/**
 * The inbox.
 *
 * Everything that names the signed-in user, gathered into one list: the tasks
 * assigned to them, the issues they own, the comments they wrote. It is the
 * one page that answers "what is mine?".
 */
export function InboxPage() {
  const { user } = useSession();

  const inbox = useQuery({
    queryKey: ["inbox"],
    queryFn: () => api.inbox(),
  });

  if (inbox.isPending) {
    return (
      <div className="flex flex-col gap-2 p-4">
        {Array.from({ length: 4 }, (_, index) => (
          <Skeleton key={index} className="h-12 w-full" />
        ))}
      </div>
    );
  }

  if (inbox.isError) {
    return (
      <div className="p-4">
        <EmptyState
          title="Could not load your work"
          description={(inbox.error as Error).message}
        />
      </div>
    );
  }

  const { items, total } = inbox.data;

  return (
    <div>
      <PageHeader
        title="My Work"
        description={
          total === 0
            ? "Nothing is assigned to you yet."
            : `${total} ${total === 1 ? "item" : "items"} across your workspace.`
        }
      />

      {items.length === 0 ? (
        <div className="p-4">
          <EmptyState
            title="Nothing here yet"
            description={
              user?.tenant_id
                ? "Work assigned to you shows up here. Open a task and set its assignee to you."
                : "Finish setting up your organisation and your work will appear here."
            }
          />
        </div>
      ) : (
        <ul className="divide-y divide-rule">
          {items.map((item) => (
            <li key={`${item.collection}-${item.id}`}>
              <Link
                to="/c/$collection"
                params={{ collection: item.collection }}
                className="flex items-center gap-3 px-4 py-3 hover:bg-paper/60"
              >
                <InboxIcon className="h-4 w-4 shrink-0 text-pencil" />

                <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                  <span className="truncate text-sm text-ink">
                    {titleOf(item.record)}
                  </span>
                  <span className="font-mono text-[11px] text-pencil">
                    {item.collection}
                    {statusOf(item.record) ? ` · ${statusOf(item.record)}` : ""}
                  </span>
                </span>

                {item.record.project_id_label ? (
                  <Badge tone="neutral">{String(item.record.project_id_label)}</Badge>
                ) : null}
              </Link>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** The title of a record, whichever field holds it. */
function titleOf(record: Record<string, unknown>): string {
  for (const field of ["title", "name", "body"]) {
    const value = record[field];
    if (typeof value === "string" && value) return value;
  }
  return "Untitled";
}

/** The status of a record, if it has one. */
function statusOf(record: Record<string, unknown>): string | null {
  for (const field of ["status", "priority", "category"]) {
    const value = record[field];
    if (typeof value === "string" && value) return value;
  }
  return null;
}
