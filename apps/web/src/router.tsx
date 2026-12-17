import { createRootRoute, createRoute, createRouter } from "@tanstack/react-router";
import { Outlet } from "@tanstack/react-router";

import { AppShell } from "./components/app-shell";
import { SignInPage } from "./pages/sign-in";
import { OnboardingPage } from "./pages/onboarding";
import { DashboardPage } from "./pages/dashboard";
import { InboxPage } from "./pages/inbox";
import { CollectionPage } from "./pages/collection";
import { MarketplacePage } from "./pages/marketplace";
import { SettingsPage } from "./pages/settings";
import { NotFoundPage } from "./pages/not-found";

const rootRoute = createRootRoute({
  component: () => <Outlet />,
});

/** The pages that need a signed-in user. */
const appRoute = createRoute({
  getParentRoute: () => rootRoute,
  id: "app",
  component: AppShell,
});

const signInRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/sign-in",
  component: SignInPage,
});

const onboardingRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/onboarding",
  component: OnboardingPage,
});

const dashboardRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/",
  component: DashboardPage,
});

const inboxRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/inbox",
  component: InboxPage,
});

const collectionRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/c/$collection",
  component: CollectionPage,
});

const marketplaceRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/marketplace",
  component: MarketplacePage,
});

const settingsRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/settings",
  component: SettingsPage,
});

const notFoundRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/$",
  component: NotFoundPage,
});

const routeTree = rootRoute.addChildren([
  signInRoute,
  appRoute.addChildren([
    onboardingRoute,
    dashboardRoute,
    inboxRoute,
    collectionRoute,
    marketplaceRoute,
    settingsRoute,
  ]),
  notFoundRoute,
]);

export { routeTree };
export const router = createRouter({ routeTree });

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
