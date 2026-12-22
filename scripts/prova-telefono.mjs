// Prova del telefono con un browser vero e fotocamera/microfono finti.
// Uso: BROWSER=chromium|firefox|webkit node scripts/prova-telefono.mjs <indirizzo> [secondi]
import { createRequire } from "module";
const require = createRequire(import.meta.url);
const pw = require("playwright");

const url = process.argv[2];
const secondi = Number(process.argv[3] || 8);
const nome = process.env.BROWSER || "chromium";
const avvio = {
  chromium: {
    args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", "--autoplay-policy=no-user-gesture-required"],
  },
  firefox: {
    firefoxUserPrefs: {
      "media.navigator.streams.fake": true,
      "media.navigator.permission.disabled": true,
      "media.autoplay.default": 0,
      // Solo per la prova: il centralino è su 127.0.0.1 e Firefox di norma
      // non usa l'interfaccia locale per ICE (in rete vera non serve).
      "media.peerconnection.ice.loopback": true,
    },
  },
  // WebKit di Playwright usa dispositivi di cattura finti da sé.
  webkit: {},
}[nome];
if (!avvio) throw new Error("browser sconosciuto: " + nome);
console.log("BROWSER " + nome);
const browser = await pw[nome].launch(avvio);
const contesto = await browser.newContext({
  viewport: { width: 390, height: 844 },
  ...(nome === "chromium" ? {} : { permissions: nome === "firefox" ? [] : ["camera", "microphone"] }),
});
const page = await contesto.newPage();
page.on("console", (m) => console.log("console:", m.text()));
await page.goto(url);
if (page.url().includes("#")) throw new Error("il segreto è rimasto nell'indirizzo");
await page.click("#avvia");
await page.waitForSelector("#stato.on", { timeout: 15000 });
console.log("STATO collegato");
await page.waitForTimeout(secondi * 1000);
const s = await page.evaluate(async () => {
  const r = await window.irssStatistiche();
  const out = {};
  r.forEach((v) => {
    if (v.type === "inbound-rtp" && v.kind === "audio") out.audioRicevuto = v.packetsReceived;
    if (v.type === "outbound-rtp" && v.kind === "video") { out.videoInviato = v.framesEncoded; out.codec = v.codecId; }
  });
  return out;
});
console.log("TELEFONO " + JSON.stringify(s));
await page.screenshot({ path: process.env.SCHERMATA || "/tmp/telefono.png" });
await browser.close();
if (!(s.audioRicevuto > 0)) { console.error("nessun audio dal tecnico"); process.exit(1); }
