const { chromium } = require(
    require.resolve("playwright-core", { paths: ["./.ui-test"] }),
  ),
  fs = require("fs");
(async () => {
  const browser = await chromium.launch({ channel: "chrome", headless: true });
  try {
    const p = await browser.newPage({
      viewport: { width: 1180, height: 850 },
      deviceScaleFactor: 1,
    });
    await p.route("http://localhost/**", (route) => {
      const name = new URL(route.request().url()).pathname;
      if (name === "/")
        return route.fulfill({
          contentType: "text/html",
          body: '<div id="root"></div>',
        });
      return route.fulfill({ path: "dist" + name });
    });
    await p.goto("http://localhost/");
    await p.evaluate(() => {
      window.__TAURI_INTERNALS__ = {
        invoke: async (c) =>
          ({
            machine: {
              system: "C:",
              os: "Windows 11",
              cpu: "AMD Ryzen 9 5900X",
            },
            vitals: {
              ticks: 200,
              idle: 100,
              memory: 34359738368,
              available: 19756849561,
            },
            storage_drives: [
              { root: "C:", total: 2000000000000, free: 500000000000 },
            ],
            scan: { items: [], skipped: 0, generation: 1 },
            startup_list: [{ enabled: true }, { enabled: true }],
            drivers: [{ code: 31 }],
            available_updates: [
              "1. Available update",
              "2. Available update",
              "3. Available update",
            ],
          })[c],
      };
    });
    for (const file of fs.readdirSync("dist/assets")) {
      const path = "dist/assets/" + file;
      if (file.endsWith("js"))
        await p.addScriptTag({
          content: fs.readFileSync(path, "utf8"),
          type: "module",
        });
      else if (file.endsWith("css")) await p.addStyleTag({ path });
    }
    await p.locator("img.brand").evaluate((img) => img.decode());
    await p.waitForTimeout(300);
    await p.screenshot({ path: "screenshots/dashboard.png", fullPage: true });
    await p.getByText("NetOptimizer", { exact: true }).click();
    await p.waitForTimeout(250);
    await p.screenshot({
      path: "screenshots/netoptimizer.png",
      fullPage: true,
    });
    await p.locator(".version").click();
    await p.getByText("Open source licenses", { exact: true }).first().click();
    const view = p.locator(".licenseView pre");
    await view.waitFor({ timeout: 4000 });
    const text = await view.innerText();
    for (const phrase of [
      "Lucide Icons",
      "selectors-0.41.0.crate",
      "Permission is hereby granted",
      "Bill Avery",
    ])
      if (!text.includes(phrase)) throw Error(phrase);
    await p.keyboard.press("Escape");
    if (!(await p.locator(".releaseDialog").isVisible()))
      throw Error("parent closed");
    console.log("License dialog OK");
  } finally {
    await browser.close();
  }
})();
