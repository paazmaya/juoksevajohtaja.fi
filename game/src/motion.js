// Browser sensor permissions require a direct user gesture, including inside the game's iframe.
export function bindMotionControls(onInput) {
  const panel = document.getElementById("motion-controls");
  const button = document.getElementById("btn-motion-enable");
  const status = document.getElementById("motion-status");
  if (!matchMedia("(pointer: coarse)").matches && navigator.maxTouchPoints === 0) return;
  panel.hidden = false;

  let enabled = false;
  let suspended = false;
  let neutral = null;
  let direction = 0;
  let motionSeen = false;
  let jumpArmed = true;
  let lastJump = -Infinity;
  let lastMotion = 0;
  let waitingSince = 0;
  let watchdog = null;

  function send(nextDirection, jump = false, force = false) {
    if (force || nextDirection !== direction || jump) onInput(nextDirection, jump);
    direction = nextDirection;
  }

  function fail(message) {
    enabled = false;
    clearInterval(watchdog);
    send(0, false, true);
    panel.hidden = false;
    button.disabled = false;
    button.textContent = "Yritä liikeohjausta uudelleen";
    status.textContent = message;
  }

  function ready() {
    if (neutral && motionSeen) panel.hidden = true;
  }

  function reset() {
    neutral = null;
    motionSeen = false;
    jumpArmed = true;
    lastMotion = performance.now();
    waitingSince = lastMotion;
    send(0, false, true);
  }

  button.addEventListener("click", async () => {
    button.disabled = true;
    status.textContent = "Pidä puhelin hetki paikallaan normaalissa peliasennossa.";
    try {
      if (!window.isSecureContext) {
        throw new Error("Liikeohjaus vaatii suojatun HTTPS-yhteyden.");
      }
      const sensors = [window.DeviceOrientationEvent, window.DeviceMotionEvent];
      if (sensors.some((sensor) => !sensor)) {
        throw new Error("Selain tai laite ei tue liikeohjausta. Voit käyttää näppäimistöä.");
      }
      // Start both requests before awaiting either one, while user activation is still available.
      const permissions = await Promise.all(
        sensors.map((sensor) =>
          typeof sensor.requestPermission === "function" ? sensor.requestPermission() : "granted",
        ),
      );
      if (permissions.some((permission) => permission !== "granted")) {
        throw new Error(
          "Liikeohjauksen lupaa ei myönnetty. Tarkista selaimen liikeanturien luvat.",
        );
      }
      clearInterval(watchdog);
      reset();
      enabled = true;
      suspended = false;
      watchdog = setInterval(() => {
        if (suspended || document.hidden) return;
        const now = performance.now();
        if (
          ((!neutral || !motionSeen) && now - waitingSince > 5000) ||
          (motionSeen && now - lastMotion > 2000)
        ) {
          fail("Liikeantureista ei saada tietoja. Tarkista laitteen ja selaimen luvat.");
        }
      }, 500);
    } catch (error) {
      console.warn("Liikeohjauksen käyttöönotto epäonnistui:", error);
      fail(`Liikeohjaus ei ole käytössä. ${error.message}`);
    } finally {
      button.disabled = false;
    }
  });

  window.addEventListener("deviceorientation", (event) => {
    if (!enabled || suspended || document.hidden) return;
    if (!Number.isFinite(event.beta) || !Number.isFinite(event.gamma)) {
      send(0, false, true);
      return;
    }
    const angle = screen.orientation?.angle ?? window.orientation ?? 0;
    if (!neutral || neutral.angle !== angle) {
      neutral = { beta: event.beta, gamma: event.gamma, angle };
      jumpArmed = true;
      send(0, false, true);
      ready();
      return;
    }
    const difference = (value, base) => ((value - base + 540) % 360) - 180;
    const radians = (angle * Math.PI) / 180;
    const tilt =
      difference(event.gamma, neutral.gamma) * Math.cos(radians) -
      difference(event.beta, neutral.beta) * Math.sin(radians);
    const next =
      tilt > 12
        ? 1
        : tilt < -12
          ? -1
          : direction === 1 && tilt > 6
            ? 1
            : direction === -1 && tilt < -6
              ? -1
              : 0;
    if (motionSeen) send(next);
  });

  window.addEventListener("devicemotion", (event) => {
    if (!enabled || suspended || document.hidden) return;
    const raw = event.accelerationIncludingGravity;
    if (!raw || ![raw.x, raw.y, raw.z].every(Number.isFinite)) return;
    const sample = [raw.x, raw.y, raw.z];
    const length = Math.hypot(...sample);
    motionSeen = true;
    lastMotion = performance.now();
    ready();
    const acceleration = event.acceleration;
    const linear =
      acceleration && [acceleration.x, acceleration.y, acceleration.z].every(Number.isFinite)
        ? [acceleration.x, acceleration.y, acceleration.z]
        : null;
    // Both readings use device coordinates: subtracting them gives the current up vector.
    // Without gravity-free readings, use magnitude so rotating stationary gravity cannot jump.
    const gravity = linear ? sample.map((value, index) => value - linear[index]) : null;
    const gravityLength = gravity ? Math.hypot(...gravity) : 0;
    const lift = linear
      ? gravityLength > 1
        ? linear.reduce((sum, value, index) => sum + (value * gravity[index]) / gravityLength, 0)
        : 0
      : length - 9.81;
    if (lift < 1.5) jumpArmed = true;
    if (neutral && jumpArmed && lift > 4 && lastMotion - lastJump > 750) {
      jumpArmed = false;
      lastJump = lastMotion;
      send(direction, true);
    }
  });

  window.addEventListener("blur", () => {
    suspended = true;
    if (enabled) reset();
  });
  window.addEventListener("focus", () => {
    suspended = false;
    if (enabled) reset();
  });
  document.addEventListener("visibilitychange", () => {
    suspended = document.hidden;
    if (enabled) reset();
  });
  const rotate = () => {
    if (enabled) reset();
  };
  screen.orientation?.addEventListener("change", rotate);
  window.addEventListener("orientationchange", rotate);
}
