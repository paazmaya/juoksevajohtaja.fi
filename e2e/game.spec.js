const { test, expect } = require("@playwright/test");

async function moveToDistance(page, target, direction = "right") {
  const key = direction === "right" ? "ArrowRight" : "ArrowLeft";
  await page.keyboard.down(key);
  await expect
    .poll(
      async () => {
        const distance = Number(await page.locator("#distance-value").textContent());
        return direction === "right" ? distance >= target : distance <= target;
      },
      { intervals: [16], timeout: 10000 },
    )
    .toBe(true);
  await page.keyboard.up(key);
}

async function recordDraws(page) {
  await page.addInitScript(() => {
    const clearRect = CanvasRenderingContext2D.prototype.clearRect;
    const drawImage = CanvasRenderingContext2D.prototype.drawImage;
    CanvasRenderingContext2D.prototype.clearRect = function (...args) {
      if (this.canvas.id === "game-canvas") window.gameDraws = [];
      return clearRect.apply(this, args);
    };
    CanvasRenderingContext2D.prototype.drawImage = function (image, ...args) {
      if (this.canvas.id === "game-canvas") {
        const transform = this.getTransform();
        window.gameDraws.push({
          src: new URL(image.src).pathname,
          x: transform.a < 0 ? transform.e - args[2] : args[0],
          y: args[1],
          width: args[2],
          height: args[3],
        });
      }
      return drawImage.call(this, image, ...args);
    };
  });
}

async function mockSensors(page, permission = "granted") {
  await page.addInitScript((permission) => {
    window.permissionRequests = [];
    for (const name of ["DeviceOrientationEvent", "DeviceMotionEvent"]) {
      Object.defineProperty(window[name], "requestPermission", {
        configurable: true,
        value: () => {
          window.permissionRequests.push({ name, active: navigator.userActivation.isActive });
          return permission === "rejected"
            ? Promise.reject(new Error("Sensor permission failed"))
            : Promise.resolve(permission);
        },
      });
    }
    if (permission === "unsupported") {
      Object.defineProperty(window, "DeviceMotionEvent", { value: undefined });
    }
    window.sensors = {
      beta: 30,
      gamma: 0,
      angle: 0,
      acceleration: { x: 0, y: 0, z: 0 },
      accelerationIncludingGravity: { x: 0, y: 0, z: 9.81 },
    };
    Object.defineProperty(screen.orientation, "angle", { get: () => window.sensors.angle });
    setInterval(() => {
      if (!window.sensorsActive) return;
      const { beta, gamma, acceleration, accelerationIncludingGravity } = window.sensors;
      window.dispatchEvent(Object.assign(new Event("deviceorientation"), { beta, gamma }));
      window.dispatchEvent(
        Object.assign(new Event("devicemotion"), { acceleration, accelerationIncludingGravity }),
      );
    }, 50);
  }, permission);
  await page.reload();
  await expect(page.locator("#game-loader")).toHaveCount(0);
}

async function expectStopped(page) {
  await page.waitForTimeout(150);
  const distance = await page.locator("#distance-value").textContent();
  await page.waitForTimeout(250);
  await expect(page.locator("#distance-value")).toHaveText(distance);
}

// The game is a separate Trunk build at /peli-app/. On the site it is embedded at /peli (see site.spec.js);
// these tests exercise it standalone.
test.describe("Juokseva Johtaja 2D Running Game UI", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/peli-app/");
  });

  test("removes the running-host loader once the game WebAssembly has started", async ({
    page,
  }) => {
    await expect(page.locator("#game-loader")).toHaveCount(0);
    await expect(page.locator("html")).not.toHaveClass(/embedded/);
  });

  test("loads full-screen canvas and in-game UI with back link and instructions button", async ({
    page,
  }) => {
    const canvas = page.locator("#game-canvas");
    await expect(canvas).toBeVisible();

    const backLink = page.locator("#btn-back-link");
    await expect(backLink).toBeVisible();
    await expect(backLink).toHaveAttribute("href", "/");

    const instructionsBtn = page.locator("#btn-instructions");
    await expect(instructionsBtn).toBeVisible();

    const stateLabel = page.locator("#game-state-label");
    await expect(stateLabel).toBeVisible();
    await expect(stateLabel).toHaveText("START");

    const distanceValue = page.locator("#distance-value");
    await expect(distanceValue).toHaveText("0");

    const scoreValue = page.locator("#score-value");
    await expect(scoreValue).toHaveText("0");
  });

  test("opens and closes the dimmed About / Instructions overlay", async ({ page }) => {
    const aboutOverlay = page.locator("#about-overlay");
    const instructionsBtn = page.locator("#btn-instructions");
    const closeBtn = page.locator("#btn-close-about");
    const continueBtn = page.locator("#btn-about-continue");

    // Initially hidden
    await expect(aboutOverlay).toHaveClass(/hidden/);

    // Open overlay
    await instructionsBtn.click();
    await expect(aboutOverlay).not.toHaveClass(/hidden/);
    await expect(page.locator("#about-title")).toContainText("Juokseva Johtaja");
    await expect(page.locator(".about-body")).toContainText("Nuoli oikealle");

    // Close overlay with close button
    await closeBtn.click();
    await expect(aboutOverlay).toHaveClass(/hidden/);

    // Reopen and close with continue button
    await instructionsBtn.click();
    await expect(aboutOverlay).not.toHaveClass(/hidden/);
    await continueBtn.click();
    await expect(aboutOverlay).toHaveClass(/hidden/);

    // Reopen and close with ESC key
    await instructionsBtn.click();
    await expect(aboutOverlay).not.toHaveClass(/hidden/);
    await page.keyboard.press("Escape");
    await expect(aboutOverlay).toHaveClass(/hidden/);
  });

  test("runners only move via arrow keys (not automatically)", async ({ page }) => {
    const stateLabel = page.locator("#game-state-label");
    const distanceValue = page.locator("#distance-value");
    const canvas = page.locator("#game-canvas");

    await expect(stateLabel).toHaveText("START");

    // Click canvas to start
    await canvas.click();
    await expect(stateLabel).toHaveText("RUNNING", { timeout: 5000 });

    // With no arrow keys pressed, distance should NOT move automatically
    await page.waitForTimeout(400);
    const initialDist = Number.parseInt((await distanceValue.textContent()) || "0", 10);
    expect(initialDist).toBe(0);

    // Hold ArrowRight: distance should now increase
    await page.keyboard.down("ArrowRight");
    await expect(async () => {
      const currentDist = Number.parseInt((await distanceValue.textContent()) || "0", 10);
      expect(currentDist).toBeGreaterThan(0);
    }).toPass({ timeout: 5000 });

    // Release ArrowRight: distance stops advancing
    await page.keyboard.up("ArrowRight");
    await page.waitForTimeout(200);
    const pausedDist = Number.parseInt((await distanceValue.textContent()) || "0", 10);
    await page.waitForTimeout(300);
    const afterPauseDist = Number.parseInt((await distanceValue.textContent()) || "0", 10);
    expect(afterPauseDist).toBe(pausedDist);
  });

  test("in-game quiz interactive elements exist within the game", async ({ page }) => {
    const quizLayer = page.locator("#quiz-interactive-layer");
    const questionText = page.locator("#quiz-question-0");
    const choiceA = page.locator("#btn-choice-0-a");
    const choiceB = page.locator("#btn-choice-0-b");

    // Hidden until the runner hits the question box from below.
    await expect(quizLayer).toHaveClass(/hidden/);
    await expect(questionText).toBeAttached();
    await expect(choiceA).toBeAttached();
    await expect(choiceB).toBeAttached();
  });

  test("serves episode 1 level JSON correctly", async ({ page }) => {
    const response = await page.request.get("/peli-app/assets/levels/episode_1_undisclosed.json");
    expect(response.ok()).toBeTruthy();

    const level = await response.json();
    expect(level.id).toBe("1-1-undisclosed");
    expect(level.trackLength).toBeGreaterThan(0);
    expect(level.checkpoints.length).toBeGreaterThanOrEqual(1);

    for (const cp of level.checkpoints) {
      expect(cp.options.length).toBe(2);
      const correctOptions = cp.options.filter((o) => o.isCorrect);
      expect(correctOptions.length).toBe(1);
    }
  });

  test("switches episode plans, reaches the new quiz and resets when switching back", async ({
    page,
  }) => {
    await expect(page.locator("#game-loader")).toHaveCount(0);
    await page.locator("#btn-instructions").click();
    await page.getByRole("link", { name: "Jakso 2:" }).click();
    await expect(page).toHaveURL(/\?level=1-2-yhteinen-suunta$/);
    await expect(page).toHaveTitle(/Yhteinen suunta \(testijakso\)/);
    await expect(page.locator("#game-loader")).toHaveCount(0);
    await expect(page.locator("#distance-value")).toHaveText("0");
    await moveToDistance(page, 400);
    await expect(page.locator("#quiz-0")).toHaveClass(/hidden/);
    await page.keyboard.press("Space");
    await expect(page.locator("#quiz-0")).not.toHaveClass(/hidden/);
    await expect(page.locator("#quiz-question-0")).toHaveText(
      "Miten tiimille rakennetaan yhteinen suunta?",
    );
    await expect(page.locator("#btn-choice-0-a")).toHaveCSS("color", "rgba(0, 0, 0, 0)");
    const initialX = (await page.locator("#quiz-0").boundingBox()).x;
    await moveToDistance(page, 600);
    await expect(page.locator("#game-state-label")).toHaveText("RUNNING");
    expect((await page.locator("#quiz-0").boundingBox()).x).toBeLessThan(initialX - 40);
    await moveToDistance(page, 400, "left");
    await page.locator("#btn-choice-0-b").click();
    await expect(page.locator("#quiz-feedback-0")).toContainText("Väärin!");
    await expect(page.locator("#btn-choice-0-a")).toBeEnabled();
    await page.locator("#btn-choice-0-a").click();
    await expect(page.locator("#quiz-feedback-0")).toContainText("Oikein!");
    await page.locator("#btn-instructions").click();
    await page.getByRole("link", { name: "Jakso 1:" }).click();
    await expect(page).toHaveTitle(/Undisclosed/);
    await expect(page.locator("#game-state-label")).toHaveText("START");
    await expect(page.locator("#distance-value")).toHaveText("0");
  });

  test("several hit boxes keep separate questions open for a return visit", async ({ page }) => {
    await page.goto("/peli-app/?level=1-2-yhteinen-suunta");
    await expect(page.locator("#game-loader")).toHaveCount(0);
    await moveToDistance(page, 400);
    await page.keyboard.press("Space");
    await expect(page.locator("#quiz-0")).not.toHaveClass(/hidden/);
    await moveToDistance(page, 1000);
    await page.keyboard.press("Space");
    await expect(page.locator("#quiz-1")).not.toHaveClass(/hidden/);
    await expect(page.locator("#quiz-0")).not.toHaveClass(/hidden/);
    await moveToDistance(page, 400, "left");
    await page.keyboard.press("1");
    await expect(page.locator("#quiz-feedback-0")).toContainText("Oikein!");
    await expect(page.locator("#quiz-feedback-1")).toHaveText("");
    await expect(page.locator("#quiz-0")).toHaveClass(/hidden/);
    await expect(page.locator("#quiz-1")).not.toHaveClass(/hidden/);
  });

  test("unknown level identifiers show a visible load error", async ({ page }) => {
    await page.goto("/peli-app/?level=missing");
    await expect(page.locator("#game-loader")).toContainText("Tuntematon pelitaso: missing");
  });

  test("draws the asset characters, planned obstacles and seamless parallax layers", async ({
    page,
  }) => {
    await recordDraws(page);
    await page.reload();
    await expect(page.locator("#game-loader")).toHaveCount(0);
    await page.locator("#game-canvas").click();

    await expect
      .poll(() =>
        page.evaluate(
          () =>
            [
              "/player/idle.png",
              "/obstacle_hurdle.png",
              "/layer1_sky.png",
              "/layer2_midground.png",
              "/layer3_foreground.png",
            ].every((name) => window.gameDraws?.some((draw) => draw.src.endsWith(name))) &&
            window.gameDraws.some((draw) => /\/adventurer\/walk[12]\.png$/.test(draw.src)),
        ),
      )
      .toBe(true);
    const initial = await page.evaluate(() => window.gameDraws);
    const guest = initial.find((draw) => draw.src.endsWith("/player/idle.png"));
    const host = initial.find((draw) => /\/adventurer\/walk[12]\.png$/.test(draw.src));
    expect(guest).toBeTruthy();
    expect(host).toBeTruthy();
    expect(host.x).toBeGreaterThan(guest.x);
    expect(guest.width).toBe(guest.height);
    expect(host.width).toBe(host.height);
    expect(initial.find((draw) => draw.src.endsWith("/obstacle_hurdle.png"))).toMatchObject({
      x: 770,
      width: 35,
      height: 42,
    });

    await page.keyboard.down("ArrowRight");
    await expect
      .poll(async () => Number(await page.locator("#distance-value").textContent()))
      .toBeGreaterThan(100);
    await page.keyboard.up("ArrowRight");
    const moved = await page.evaluate(() => window.gameDraws);
    const offsets = ["layer1_sky.png", "layer2_midground.png", "layer3_foreground.png"].map(
      (name) => {
        const tiles = moved.filter((draw) => draw.src.endsWith(name));
        expect(tiles.length).toBe(2);
        expect(tiles[0].x + tiles[0].width).toBeCloseTo(tiles[1].x);
        return -tiles[0].x;
      },
    );
    expect(offsets[0]).toBeGreaterThan(0);
    expect(offsets[1]).toBeCloseTo(offsets[0] * 3);
    expect(offsets[2]).toBeCloseTo(offsets[0] * 9);

    await page.keyboard.press("Space");
    await expect
      .poll(() =>
        page.evaluate(
          () => window.gameDraws.filter((draw) => draw.src.endsWith("/player/jump.png")).length,
        ),
      )
      .toBe(1);
  });

  test("removes bottom controls and offers sensor permissions only on touch devices", async ({
    page,
    isMobile,
  }) => {
    await expect(page.locator("#game-loader")).toHaveCount(0);
    await expect(
      page.locator("#touch-controls, #btn-touch-left, #btn-touch-right, #btn-jump-touch"),
    ).toHaveCount(0);
    await expect(page.locator("#motion-controls")).toBeVisible({ visible: isMobile });
  });

  test("mobile sensors calibrate, run both ways, lift to jump and stop on interruption", async ({
    page,
    isMobile,
  }) => {
    test.skip(!isMobile, "Phone-only permission UI");
    await recordDraws(page);
    await mockSensors(page);
    await page.locator("#btn-motion-enable").click();
    expect(await page.evaluate(() => window.permissionRequests)).toEqual([
      { name: "DeviceOrientationEvent", active: true },
      { name: "DeviceMotionEvent", active: true },
    ]);
    await page.evaluate(() => {
      window.sensorsActive = true;
    });
    await expect(page.locator("#motion-controls")).toBeHidden();
    await expectStopped(page);
    await expect(page.locator("#distance-value")).toHaveText("0");

    await page.evaluate(() => {
      window.sensors.gamma = 20;
    });
    await expect
      .poll(async () => Number(await page.locator("#distance-value").textContent()))
      .toBeGreaterThan(80);
    await page.evaluate(() => {
      window.sensors.gamma = 0;
    });
    await expectStopped(page);
    const forward = Number(await page.locator("#distance-value").textContent());
    await page.evaluate(() => {
      window.sensors.gamma = -20;
    });
    await expect
      .poll(async () => Number(await page.locator("#distance-value").textContent()))
      .toBeLessThan(forward - 30);
    await page.evaluate(() => {
      window.sensors.gamma = 0;
    });
    await expectStopped(page);

    const isJumping = () =>
      page.evaluate(() =>
        window.gameDraws.some((draw) => draw.src.endsWith("/player/jump.png") && draw.y < 350),
      );
    for (const gravityFallback of [false, true]) {
      await page.evaluate((fallback) => {
        window.sensors.acceleration = fallback ? null : { x: 0, y: 0, z: 0 };
        window.sensors.accelerationIncludingGravity = fallback
          ? { x: 9.81, y: 0, z: 0 }
          : { x: 0, y: 0, z: 9.81 };
      }, gravityFallback);
      await page.waitForTimeout(150);
      expect(await isJumping()).toBe(false); // Rotation alone is not a lift.
      await page.evaluate((fallback) => {
        window.sensors.acceleration = fallback ? null : { x: 0, y: 0, z: 6 };
        window.sensors.accelerationIncludingGravity = fallback
          ? { x: 15.81, y: 0, z: 0 }
          : { x: 0, y: 0, z: 15.81 };
      }, gravityFallback);
      await expect.poll(isJumping).toBe(true);
      await page.waitForTimeout(1200);
      expect(await isJumping()).toBe(false); // A sustained lift must not jump again after landing.
      await page.evaluate(() => {
        window.sensors.acceleration = { x: 0, y: 0, z: 0 };
        window.sensors.accelerationIncludingGravity = { x: 0, y: 0, z: 9.81 };
      });
      await page.waitForTimeout(100);
    }

    await page.evaluate(() => {
      window.sensors.gamma = 20;
    });
    await expect
      .poll(async () => Number(await page.locator("#distance-value").textContent()))
      .toBeGreaterThan(forward);
    await page.evaluate(() => window.dispatchEvent(new Event("blur")));
    await expectStopped(page);
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expectStopped(page); // The current angle becomes the new neutral.
    await page.evaluate(() => {
      window.sensors.angle = 90;
      screen.orientation.dispatchEvent(new Event("change"));
    });
    await expectStopped(page);
    const rotated = Number(await page.locator("#distance-value").textContent());
    await page.evaluate(() => {
      window.sensors.beta = 10;
    });
    await expect
      .poll(async () => Number(await page.locator("#distance-value").textContent()))
      .toBeGreaterThan(rotated + 30);
    await page.evaluate(() => {
      window.sensorsActive = false;
    });
    await expect(page.locator("#motion-status")).toContainText("ei saada tietoja", {
      timeout: 4000,
    });
    await expectStopped(page);
  });

  for (const [permission, message] of [
    ["denied", "lupaa ei myönnetty"],
    ["rejected", "Sensor permission failed"],
    ["unsupported", "ei tue liikeohjausta"],
    ["granted", "ei saada tietoja"],
  ]) {
    test(`mobile reports sensor ${permission === "granted" ? "missing data" : permission} without moving`, async ({
      page,
      isMobile,
    }) => {
      test.skip(!isMobile, "Phone-only permission UI");
      await mockSensors(page, permission);
      await page.locator("#btn-motion-enable").click();
      await expect(page.locator("#motion-status")).toContainText(message, { timeout: 7000 });
      await expect(page.locator("#btn-motion-enable")).toBeEnabled();
      await expect(page.locator("#distance-value")).toHaveText("0");
      await page.keyboard.down("ArrowRight");
      await expect
        .poll(async () => Number(await page.locator("#distance-value").textContent()))
        .toBeGreaterThan(0);
      await page.keyboard.up("ArrowRight");
    });
  }
});
