(() => {
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const each = (name, fn) => document.querySelectorAll(`[data-ax="${name}"]`).forEach((root, index) => {
    try {
      fn(root, index);
    } catch (error) {
      console.error(`Could not initialize ${name}`, error);
    }
  });
  const svgNS = "http://www.w3.org/2000/svg";
  const courier = (mode) => {
    const icon = document.createElementNS(svgNS, "use");
    icon.setAttribute("href", mode === "soft" ? "#ax-snail" : "#ax-racer");
    icon.setAttribute("class", `ax-pkt-${mode}`);
    return icon;
  };
  const show = (root) => root.querySelectorAll("[data-ax-controls]").forEach((el) => (el.hidden = false));
  const el = (tag, cls, text) => {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text) node.textContent = text;
    return node;
  };
  const reveal = (node) => {
    if (reduced.matches) return;
    node.animate(
      [{ opacity: .25, transform: "translateY(5px)" }, { opacity: 1, transform: "none" }],
      { duration: 280, easing: "ease-out" },
    );
  };

  each("packet-path", (root) => {
    const play = root.querySelector("[data-ax-play]");
    const layer = root.querySelector("[data-ax-dots]");
    const makeStream = (mode, count) => {
      const slow = mode === "soft";
      const path = root.querySelector(`[data-route="${mode}"]`);
      const length = path.getTotalLength();
      const dots = Array.from({ length: count }, () => {
        const dot = courier(mode);
        layer.append(dot);
        return dot;
      });
      return (progress) => dots.forEach((dot, i) => {
        const p = progress(i / count);
        if (p < 0 || p >= 1) {
          dot.style.display = "none";
          return;
        }
        const { x, y } = path.getPointAtLength(length * p);
        const size = Math.min(1, p * 12, (1 - p) * 12);
        const bob = Math.sin(clock * (slow ? 6 : 20) + i * 2) * (slow ? 1 : .35);
        dot.style.display = "";
        dot.setAttribute("transform", `translate(${x} ${y + bob * 1.8}) scale(${size}) rotate(${bob * 4})`);
      });
    };
    layer.replaceChildren();
    const cpu = makeStream("soft", 5);
    const bypass = makeStream("hard", 4);
    // Spend nearly half the trip crossing the CPU, keeping the queue in motion.
    const viaCPU = (t) => {
      if (t < .28) return t * .4 / .28;
      if (t < .72) return .4 + (t - .28) * .2 / .44;
      return .6 + (t - .72) * .4 / .28;
    };
    let playing = !reduced.matches;
    let visible = false;
    let frame = 0;
    let last = 0;
    let clock = 0;
    const draw = () => {
      if (root.dataset.mode === "soft") {
        cpu((offset) => viaCPU((clock / 8 + offset) % 1));
        bypass(() => -1);
      } else {
        // One snail represents the whole setup exchange.
        cpu((offset) => offset === 0 ? viaCPU(clock / 2.4) : -1);
        bypass((offset) => ((clock - 2.3) / 1.25 - offset) % 1);
      }
    };
    const tick = (now) => {
      clock += Math.min(60, now - last) / 1000;
      last = now;
      draw();
      frame = requestAnimationFrame(tick);
    };
    const sync = () => {
      cancelAnimationFrame(frame);
      play.querySelector("span").textContent = playing ? "Pause" : "Play";
      play.toggleAttribute("data-playing", playing);
      if (playing && visible && !document.hidden) {
        last = performance.now();
        frame = requestAnimationFrame(tick);
      }
    };
    const select = () => {
      root.dataset.mode = root.querySelector("input:checked").value;
      clock = root.dataset.mode === "soft" ? .55 : playing ? .15 : 4.5;
      draw();
    };
    play.addEventListener("click", () => {
      playing = !playing;
      sync();
    });
    root.querySelector(".ax-seg").addEventListener("change", select);
    reduced.addEventListener("change", () => {
      playing = !reduced.matches;
      select();
      sync();
    });
    document.addEventListener("visibilitychange", sync);
    new IntersectionObserver(([entry]) => {
      visible = entry.isIntersecting;
      sync();
    }).observe(layer.ownerSVGElement);
    select();
    sync();
    show(root);
  });

  each("throughput", (root) => {
    const chart = root.querySelector("[data-ax-chart]");
    const caption = root.querySelector("[data-ax-caption]");
    const range = root.querySelector('input[type="range"]');
    const replay = root.querySelector("[data-ax-replay]");
    const wrapper = root.querySelector("[data-ax-table]");
    const table = wrapper.querySelector("table");
    const rows = [...table.tBodies[0].rows].map((tr) => {
      const [group, stage, value, how] = [...tr.cells].map((td) => td.textContent.trim());
      return { group, stage, value, how, ...tr.dataset };
    });
    let timer = 0;
    const stop = () => {
      clearInterval(timer);
      timer = 0;
      replay.textContent = "Replay";
    };
    const describe = (index) => {
      const row = rows[index];
      bars.forEach((bar, i) => bar.setAttribute("aria-pressed", String(i === index)));
      caption.replaceChildren(el("strong", "", `${row.stage}: ${row.value} Mbit/s. `), row.how);
      reveal(caption);
    };
    const bars = rows.map((row, i) => {
      if (row.group !== rows[i - 1]?.group) chart.append(el("p", "ax-tp-group", row.group));
      const bar = el("button", "ax-tp-row");
      bar.type = "button";
      bar.setAttribute("aria-label", `${row.group}, ${row.stage}: ${row.value} megabits per second`);
      bar.dataset.mode = row.mode;
      const track = el("span", "ax-tp-track");
      const fill = el("span", "ax-tp-fill");
      fill.style.setProperty("--finish", `${(row.hi || row.lo) / 10}%`);
      const icon = document.createElementNS(svgNS, "svg");
      icon.setAttribute("viewBox", "-32 -20 66 40");
      icon.setAttribute("aria-hidden", "true");
      icon.append(courier(row.mode));
      fill.append(icon);
      track.append(fill);
      bar.append(el("span", "ax-tp-label", row.stage), track, el("span", "ax-tp-value", row.value));
      bar.addEventListener("click", () => {
        stop();
        if (i >= Number(range.value)) setStep(i + 1);
        else describe(i);
      });
      chart.append(bar);
      return bar;
    });
    const setStep = (step) => {
      range.value = step;
      range.setAttribute("aria-valuetext", `${step} of ${rows.length}: ${rows[step - 1].stage}`);
      bars.forEach((bar, i) => bar.toggleAttribute("data-off", i >= step));
      describe(step - 1);
    };
    range.max = rows.length;
    range.addEventListener("input", () => {
      stop();
      setStep(Number(range.value));
    });
    replay.addEventListener("click", () => {
      if (timer) return stop();
      let step = 1;
      setStep(step);
      replay.textContent = "Stop";
      timer = setInterval(() => {
        setStep(++step);
        if (step === rows.length) stop();
      }, 2000);
    });
    const details = el("details");
    wrapper.before(details);
    details.append(el("summary", "", "Data table"), wrapper);
    caption.hidden = false;
    show(root);
    setStep(rows.length);
    const seen = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) {
        stop();
        return;
      }
      if (chart.hasAttribute("data-seen")) return;
      chart.dataset.seen = "";
      if (!reduced.matches) chart.querySelectorAll(".ax-tp-fill").forEach((fill, i) => {
        fill.animate([{ width: "0%" }, { width: "var(--finish)" }],
          { duration: rows[i].mode === "soft" ? 1400 : 850, delay: i * 80, fill: "backwards", easing: "ease-out" });
      });
    }, { threshold: .12 });
    seen.observe(chart);
  });

  each("slots", (root) => {
    const list = root.querySelector(".ax-steps");
    const steps = [...list.children];
    const slots = root.querySelectorAll("[data-slot]");
    const prev = root.querySelector("[data-ax-prev]");
    const next = root.querySelector("[data-ax-next]");
    const outcome = root.querySelector("[data-ax-outcome]");
    const progress = root.querySelector(".ax-progress");
    const status = root.querySelector('[role="status"]');
    const labels = { running: "Running", default: "Next boot", writing: "Writing", trial: "Trial", crashed: "Hung" };
    const selectedSteps = () => {
      const choice = outcome.querySelector("input:checked").value;
      return steps.filter((step) => !step.dataset.when || step.dataset.when === choice);
    };
    let index = 0;
    const render = () => {
      const path = selectedSteps();
      const step = path[index];
      steps.forEach((item) => item.toggleAttribute("data-current", item === step));
      reveal(step);
      slots.forEach((slot) => {
        const badges = slot.querySelector(".ax-badges");
        badges.replaceChildren();
        for (const [key, name] of Object.entries(labels)) {
          const active = step.dataset[key] === slot.dataset.slot;
          slot.toggleAttribute(`data-${key}`, active);
          if (active) badges.append(el("span", `ax-badge ax-${key}`, name));
        }
      });
      if (index === 0 && document.activeElement === prev) next.focus({ preventScroll: true });
      prev.disabled = index === 0;
      next.textContent = index === path.length - 1 ? "Restart" : "Next →";
      progress.textContent = `${index + 1} / ${path.length}`;
      const running = step.dataset.running ? `Running: ${step.dataset.running}.` : "C has hung.";
      status.textContent = `Step ${index + 1} of ${path.length}. ${running} Next boot: ${step.dataset.default}. ${step.textContent}`;
      root.dataset.step = index + 1;
    };
    prev.addEventListener("click", () => {
      index--;
      render();
    });
    next.addEventListener("click", () => {
      index = (index + 1) % selectedSteps().length;
      render();
    });
    outcome.addEventListener("change", render);
    list.dataset.js = "";
    show(root);
    render();
  });

  each("tabs", (root, group) => {
    root.querySelectorAll(":scope > .code-grid").forEach((grid) => grid.replaceWith(...grid.children));
    const frames = [...root.querySelectorAll(":scope > .code-frame")];
    if (frames.length < 2) return;
    const bar = el("div", "ax-tablist");
    bar.setAttribute("role", "tablist");
    bar.setAttribute("aria-label", "Code examples");
    const tabs = frames.map((frame, i) => {
      const label = frame.querySelector("figcaption .truncate");
      const tab = el("button", "ax-tab", label ? label.textContent.trim() : `Variant ${i + 1}`);
      tab.type = "button";
      tab.id = `ax-tab-${group}-${i}`;
      frame.id = `${tab.id}-panel`;
      tab.setAttribute("role", "tab");
      tab.setAttribute("aria-controls", frame.id);
      frame.setAttribute("role", "tabpanel");
      frame.setAttribute("aria-labelledby", tab.id);
      tab.addEventListener("click", () => select(i));
      tab.addEventListener("keydown", (event) => {
        const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
        if (!step) return;
        const target = (i + step + tabs.length) % tabs.length;
        select(target);
        tabs[target].focus();
      });
      bar.append(tab);
      return tab;
    });
    const select = (index) => {
      tabs.forEach((tab, i) => {
        tab.setAttribute("aria-selected", String(i === index));
        tab.tabIndex = i === index ? 0 : -1;
        frames[i].hidden = i !== index;
      });
    };
    root.prepend(bar);
    root.dataset.js = "";
    select(0);
  });
})();
