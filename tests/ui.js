// Prueba de punta a punta sobre dist/partituras.html (requiere Playwright).
const { chromium } = require("playwright");
const path = require("path");
const fs = require("fs");
const assert = require("assert");

const out = path.join(__dirname, "out");
const url = "file://" + path.join(__dirname, "..", "dist", "partituras.html");

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1280, height: 860 }, acceptDownloads: true });
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  await page.goto(url);
  await page.waitForSelector("body[data-ready]");
  await page.screenshot({ path: `${out}/vacia.png` });
  const events = () => page.evaluate(() => view.score.events);
  const keys = async (list) => { for (const k of list.split(" ")) await page.keyboard.press(k); };

  // Metadatos.
  await page.fill("#title", "Canción de prueba");
  await page.click("#settings");
  await page.fill("#composer", "Santiago Ponte");
  await page.selectOption("#key", "1");
  await page.locator("#composer").blur();
  await page.keyboard.press("Escape");
  assert.ok(await page.isHidden("#panel"));

  // Carga por teclado: corcheas, puntillo, silencio, alteración, ligadura, tresillo, repetición.
  await keys("3 c d e f 4 g a b C 3 . e 4 d 2 c");
  await keys("[ 3 r e 4 f + g 3 a");
  await keys("v 4 g a b v 3 g 2 c t ] 5 c d e f g a b c 3 g 1 c");
  assert.strictEqual((await events()).length, 31, "se cargaron las notas");

  // Acordes y letra con avance automático.
  await page.evaluate(() => edit("select", { index: 0, extend: false }));
  await keys("k");
  await page.keyboard.type("G");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Em7");
  await page.keyboard.press("Escape");
  await page.evaluate(() => edit("select", { index: 0, extend: false }));
  await keys("l");
  await page.keyboard.type("Hoy can-to u-na can-ción");
  await page.keyboard.press("Escape");
  const lyrics = (await events()).slice(0, 7).map((e) => e.lyric);
  assert.deepStrictEqual(lyrics, ["Hoy", "can-", "to", "u-", "na", "can-", "ción"]);
  await page.keyboard.press("Escape");
  await page.screenshot({ path: `${out}/escrita.png` });

  // Clic: agrega una nota donde se apunta y selecciona al tocar una existente.
  const before = (await events()).length;
  const point = await page.evaluate(() => {
    const s = view.layout.systems.at(-1);
    const r = document.querySelectorAll(".page svg")[s.page].getBoundingClientRect();
    const k = r.width / view.layout.width;
    return { empty: [r.left + (s.xs.at(-1) + 4) * k, r.top + (s.y + 2) * k], note: [r.left + s.xs[0] * k, r.top + (s.y + 2) * k], first: s.first };
  });
  await page.mouse.move(...point.empty);
  await page.mouse.click(...point.empty);
  assert.strictEqual((await events()).length, before + 1);
  assert.strictEqual((await events()).at(-1).pitch.d, 34, "línea central en clave de sol: si4");
  await page.mouse.click(...point.note);
  assert.strictEqual(await page.evaluate(() => view.state.head), point.first);
  await keys("Escape Backspace");
  assert.strictEqual((await events()).length, before);

  // Elegir figura después de escribir afecta solo a la nota siguiente.
  await keys("3 c 4 d");
  assert.deepStrictEqual((await events()).slice(-2).map((e) => e.dur), [4, 8]);
  await keys("Backspace Backspace");

  // Ligar notas distintas: no cambia alturas y dibuja el arco.
  const pitches = async () => (await events()).map((e) => e.pitch?.d);
  await keys("Escape 3 a t f");
  const linked = await pitches();
  assert.notStrictEqual(linked.at(-1), linked.at(-2));
  assert.ok(await page.locator("path.slur").count() > 0);
  await keys("Backspace Backspace");

  // Menú sobre la nota: aparece al seleccionar, sin tapar la nota, y sus botones actúan.
  await keys("Escape");
  assert.ok(await page.isHidden("#pop"));
  await page.evaluate(() => edit("select", { index: 3, extend: false }));
  const pop = await page.locator("#pop").boundingBox();
  const note = await page.locator('g[data-i="3"]').boundingBox();
  assert.ok(pop.y + pop.height <= note.y || pop.y >= note.y + note.height, "el menú no tapa la nota");
  await page.waitForTimeout(200);
  await page.screenshot({ path: `${out}/menu.png` });
  await page.click('#pop [data-acc="-1"]');
  assert.strictEqual((await events())[3].pitch.alter, -1);
  await keys("Control+z Escape");

  // Tema oscuro: se aplica y se recuerda; la hoja sigue blanca.
  await page.click("#settings");
  await page.selectOption("#theme", "dark");
  await keys("Escape");
  assert.strictEqual(await page.evaluate(() => getComputedStyle(document.querySelector(".page")).backgroundColor), "rgb(255, 255, 255)");
  await page.screenshot({ path: `${out}/oscuro.png` });

  // Autoguardado.
  await page.reload();
  await page.waitForSelector("body[data-ready]");
  assert.strictEqual((await events()).length, before);
  assert.ok(await page.isDisabled("#undo"), "al abrir no hay nada que deshacer");

  // Guardar y abrir archivo.
  const [file] = await Promise.all([page.waitForEvent("download"), page.keyboard.press("Control+s")]);
  const saved = `${out}/guardada.partitura.json`;
  await file.saveAs(saved);
  await page.click("#menu summary");
  await page.click("#new");
  assert.strictEqual((await events()).length, 0);
  await page.setInputFiles("#file", saved);
  await page.waitForFunction((n) => view.score.events.length === n, before);

  // Tarareo: resalta la nota que suena y se detiene.
  await page.keyboard.press("Space");
  await page.waitForSelector("g.ev.playing");
  await page.keyboard.press("Space");
  assert.strictEqual(await page.locator("g.ev.playing").count(), 0);

  // Audio fuera de línea: la altura que suena es la pedida.
  for (const midi of [48, 69, 79]) {
    const hz = await page.evaluate(async (midi) => {
      const ctx = new OfflineAudioContext(1, 44100, 44100);
      hum(ctx, ctx.destination, midi, 0, 1);
      const data = (await ctx.startRendering()).getChannelData(0);
      // Autocorrelación sobre el tramo sostenido.
      let best = 0, lag = 0;
      for (let l = 30; l < 700; l++) {
        let sum = 0;
        for (let i = 8000; i < 30000; i++) sum += data[i] * data[i + l];
        if (sum > best * 1.02) { best = sum; lag = l; }
      }
      return 44100 / lag;
    }, midi);
    const want = 440 * 2 ** ((midi - 69) / 12);
    assert.ok(Math.abs(1200 * Math.log2(hz / want)) < 40, `midi ${midi}: ${hz} Hz`);
  }

  // Impresión a PDF.
  await page.emulateMedia({ media: "print" });
  const pdf = await page.pdf({ preferCSSPageSize: true, path: `${out}/partitura.pdf` });
  const pages = (pdf.toString("latin1").match(/\/Type\s*\/Page[^s]/g) || []).length;
  assert.strictEqual(pages, await page.evaluate(() => view.layout.pages.length), "páginas del PDF");
  await page.emulateMedia({ media: "screen" });

  // Pantalla chica.
  await page.setViewportSize({ width: 390, height: 780 });
  await page.screenshot({ path: `${out}/celular.png` });
  for (const b of await page.locator("#dock button").all()) {
    const box = await b.boundingBox();
    assert.ok(box.x >= 0 && box.x + box.width <= 390, "todo el dock entra en el celular");
  }
  await page.setViewportSize({ width: 1280, height: 860 });

  // Rendimiento con CPU seis veces más lenta.
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Emulation.setCPUThrottlingRate", { rate: 6 });
  for (const n of [100, 500]) {
    const ms = await page.evaluate((n) => {
      const events = Array.from({ length: n }, (_, i) => ({ dur: i % 3 ? 8 : 4, pitch: { d: 28 + (i % 10) } }));
      edit("load", { score: { events } });
      const times = [];
      for (let i = 0; i < 15; i++) {
        const t = performance.now();
        edit("note", { step: i % 7 });
        document.body.offsetHeight;
        times.push(performance.now() - t);
      }
      return times.sort((a, b) => a - b)[7];
    }, n);
    console.log(`${n} notas, CPU /6: ${ms.toFixed(1)} ms por tecla (mediana)`);
  }

  assert.deepStrictEqual(errors, []);
  await browser.close();
  console.log("OK");
})().catch((e) => { console.error(e); process.exit(1); });
