import "./chiaviBrowser"; // first: old browser keys get their new name before any read
import { avvia } from "@/avvio";
import { addIdeFonts } from "@/ui/fontIde";
import { ApriSchermo } from "@/apri/ApriSchermo";
import { pannelloDelLink } from "@/viewer/paginaDalLink";
import { App } from "./App";

// The IDE typeface (not on the viewer of the panel): see ui/fontIde.ts.
addIdeFonts();
// The link of a panel's screen, `/open/<panel>` (phase L3 of the remote
// link): the gateway serves this same document there, and the page is the
// link's, not the IDE's. It is a root of its own, not a branch of `App`: the
// IDE's start (project, pages, sessions) has nothing to do on that address.
void avvia(pannelloDelLink(window.location.pathname) ? ApriSchermo : App, { apiLocale: true });
