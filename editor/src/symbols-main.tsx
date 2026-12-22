// Entry point of the symbol editor's own window (22-11-2026), twin of
// `chat-main.tsx`: the order of the calls matters, see `setForceLocalApi`.

import "./chiaviBrowser"; // first: old browser keys get their new name before any read
import { avvia } from "@/avvio";
import { addIdeFonts } from "@/ui/fontIde";
import { segnaFinestraSimboli } from "@/symbols/editor/ponteSimboli";
import { FinestraSimboli } from "@/symbols/editor/FinestraSimboli";

segnaFinestraSimboli();
// The IDE typeface (not on the viewer of the panel): see ui/fontIde.ts.
addIdeFonts();
void avvia(FinestraSimboli, { apiLocale: true });
