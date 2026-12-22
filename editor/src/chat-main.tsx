// Entry point della finestra staccata della chat.
//
// Gemello di `log-main.tsx`, e l'ordine delle chiamate conta: vedi il commento
// su `setForceLocalApi`.

import "./chiaviBrowser"; // first: old browser keys get their new name before any read
import { avvia } from "@/avvio";
import { addIdeFonts } from "@/ui/fontIde";
import { ChatWindow } from "@/components/ChatWindow";

// The IDE typeface (not on the viewer of the panel): see ui/fontIde.ts.
addIdeFonts();
void avvia(ChatWindow, { apiLocale: true });
