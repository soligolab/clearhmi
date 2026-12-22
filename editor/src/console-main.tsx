import "./chiaviBrowser"; // first: old browser keys get their new name before any read
import { avvia } from "./avvio";
import { addIdeFonts } from "@/ui/fontIde";
import { Console } from "./console/Console";

// `apiLocale: true`: la console parla solo con il runtime che la serve. Non ha
// senso puntarla a un dispositivo remoto — amministra questa installazione.
// The IDE typeface (not on the viewer of the panel): see ui/fontIde.ts.
addIdeFonts();
avvia(Console, { apiLocale: true });
