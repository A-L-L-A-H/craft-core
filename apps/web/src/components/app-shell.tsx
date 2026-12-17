import { Link, Outlet, useRouterState } from "@tanstack/react-router";
import {
  Bug,
  FolderKanban,
  Inbox,
  LayoutDashboard,
  ListChecks,
  LogOut,
  Package,
  Settings,
  Tags,
  Ticket,
  Users,
  type LucideIcon,
} from "lucide-react";

import { cn } from "@craft-zero/ui";

import { useSession } from "../lib/session";

interface NavItem {
  to: string;
  label: string;
  icon: LucideIcon;
}

/** The collections that get their own entry in the rail. */
const COLLECTIONS: NavItem[] = [
  { to: "/c/workspaces", label: "Workspaces", icon: FolderKanban },
  { to: "/c/projects", label: "Projects", icon: ListChecks },
  { to: "/c/tasks", label: "Tasks", icon: Ticket },
  { to: "/c/tickets", label: "Tickets", icon: Tags },
  { to: "/c/issues", label: "Issues", icon: Bug },
  { to: "/c/trackers", label: "Trackers", icon: LayoutDashboard },
  { to: "/c/teams", label: "Teams", icon: Users },
];

/**
 * The application shell: a narrow left rail and the content area.
 *
 * The rail is deliberately plain — the work happens in the tables.
 */
export function AppShell() {
  const { user, signOut } = useSession();
  const pathname = useRouterState({ select: (state) => state.location.pathname });

  return (
    <div className="flex min-h-screen bg-desk">
      <aside className="sticky top-0 flex h-screen w-56 shrink-0 flex-col border-r border-rule bg-paper">
        <div className="flex h-14 items-center border-b border-rule px-4">
          <span className="font-serif text-lg font-semibold tracking-tight text-ink">
            Craft Zero
          </span>
        </div>

        <nav className="flex-1 overflow-y-auto px-2 py-3">
          <NavLink to="/" icon={LayoutDashboard} label="Dashboard" active={pathname === "/"} />
          <NavLink
            to="/inbox"
            icon={Inbox}
            label="My Work"
            active={pathname.startsWith("/inbox")}
          />
          <NavLink
            to="/marketplace"
            icon={Package}
            label="Marketplace"
            active={pathname.startsWith("/marketplace")}
          />

          <div className="mt-5 px-2">
            <p className="font-mono text-[11px] text-pencil">Collections</p>
          </div>
          <div className="mt-1.5 space-y-0.5">
            {COLLECTIONS.map((item) => (
              <NavLink
                key={item.to}
                to={item.to}
                icon={item.icon}
                label={item.label}
                active={pathname === item.to}
              />
            ))}
          </div>
        </nav>

        <div className="border-t border-rule px-3 py-3">
          <div className="mb-2 min-w-0">
            <p className="truncate text-sm font-medium text-ink">{user?.name ?? "—"}</p>
            <p className="truncate font-mono text-[11px] text-pencil">
              {user?.tenant_id ? `tenant ${user.tenant_id}` : "no tenant"}
            </p>
          </div>
          <div className="flex items-center gap-1">
            <Link
              to="/settings"
              className="inline-flex h-8 flex-1 items-center gap-2 rounded-sm px-2 text-sm text-graphite transition-colors hover:bg-desk hover:text-ink"
            >
              <Settings className="size-4" />
              Settings
            </Link>
            <button
              type="button"
              onClick={signOut}
              className="inline-flex size-8 items-center justify-center rounded-sm text-graphite transition-colors hover:bg-desk hover:text-oxide"
              title="Sign out"
            >
              <LogOut className="size-4" />
              <span className="sr-only">Sign out</span>
            </button>
          </div>
        </div>
      </aside>

      <main className="min-w-0 flex-1">
        <Outlet />
      </main>
    </div>
  );
}

function NavLink({
  to,
  label,
  icon: Icon,
  active,
}: NavItem & { active: boolean }) {
  return (
    <Link
      to={to}
      className={cn(
        "flex items-center gap-2.5 rounded-sm px-2 py-1.5 text-sm transition-colors",
        active ? "bg-pine/10 font-medium text-pine" : "text-graphite hover:bg-desk hover:text-ink",
      )}
    >
      <Icon className="size-4 shrink-0" />
      <span className="truncate">{label}</span>
    </Link>
  );
}
