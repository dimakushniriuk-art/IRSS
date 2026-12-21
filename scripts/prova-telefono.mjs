// Prova del telefono con Chromium e fotocamera/microfono finti.
// Uso: node scripts/prova-telefono.mjs <indirizzo stampato da prova-telefono> [secondi]
import { createRequire } from "module";
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");

const url = process.argv[2];
const secondi = Number(process.argv[3] || 8);
const browser = await chromium.launch({
  args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", "--autoplay-policy=no-user-gesture-required"],
});
const page = await browser.newPage({ viewport: { width: 390, height: 844 } });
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
