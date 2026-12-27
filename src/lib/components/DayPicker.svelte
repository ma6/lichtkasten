<script lang="ts">
  // The calendar of "On This Day" (#112): a button and a small panel with the
  // days of one month. No year and so no weekdays, because the photos of all
  // years are shown. A native popover: Escape and a click beside it close it.
  import { tick } from "svelte";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { dayLabel, daysIn, monthName, stepDay, type MonthDay } from "$lib/timeline";

  interface Props {
    /** The day shown. */
    value: MonthDay;
    today: MonthDay;
    onpick: (day: MonthDay) => void;
  }

  let { value, today, onpick }: Props = $props();

  const id = $props.id();
  let button = $state<HTMLButtonElement>();
  let panel = $state<HTMLDivElement>();
  let open = $state(false);
  /** The day the keyboard is on; its month is the one shown. */
  let at = $state<MonthDay>({ month: 1, day: 1 });

  const days = $derived(Array.from({ length: daysIn(at.month) }, (_, i) => ({ month: at.month, day: i + 1 })));

  const same = (a: MonthDay, b: MonthDay) => a.month === b.month && a.day === b.day;

  /** Right below the button, inside the window. */
  function place() {
    if (!button || !panel) return;
    const box = button.getBoundingClientRect();
    const gap = 8;
    const left = Math.min(box.left, window.innerWidth - panel.offsetWidth - gap);
    panel.style.left = `${Math.max(gap, left)}px`;
    panel.style.top = `${box.bottom + gap}px`;
  }

  async function focusDay() {
    await tick();
    panel?.querySelector<HTMLElement>('.day[tabindex="0"]')?.focus();
  }

  function onbeforetoggle(event: ToggleEvent) {
    if (event.newState === "open") at = { ...value };
  }

  function ontoggle(event: ToggleEvent) {
    open = event.newState === "open";
    if (!open) {
      // WebKit does not focus a clicked button, so the focus would be lost.
      const focused = document.activeElement;
      if (focused === document.body || panel?.contains(focused)) button?.focus();
      return;
    }
    place();
    void focusDay();
  }

  function turn(months: number) {
    const month = ((at.month - 1 + months + 12) % 12) + 1;
    at = { month, day: Math.min(at.day, daysIn(month)) };
  }

  function pick(day: MonthDay) {
    panel?.hidePopover();
    onpick(day);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const steps: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 };
    if (event.key in steps) at = stepDay(at, steps[event.key]);
    else if (event.key === "Home") at = { ...at, day: 1 };
    else if (event.key === "End") at = { ...at, day: daysIn(at.month) };
    else if (event.key === "PageUp") turn(-1);
    else if (event.key === "PageDown") turn(1);
    else return;
    event.preventDefault();
    void focusDay();
  }
</script>

<svelte:window onresize={() => open && place()} />

<button
  bind:this={button}
  class="button opener"
  type="button"
  popovertarget={id}
  aria-haspopup="dialog"
  aria-expanded={open}
  aria-label={`${t("onThisDay.choose")}: ${dayLabel(value, i18n.locale)}`}
  title={t("onThisDay.choose")}
>
  <svg viewBox="0 0 16 16" aria-hidden="true">
    <rect x="2" y="3" width="12" height="11" rx="1.5" />
    <path d="M2 6.5h12M5.5 1.5v3M10.5 1.5v3" />
  </svg>
</button>

<div
  bind:this={panel}
  {id}
  class="panel"
  popover="auto"
  role="dialog"
  aria-label={t("onThisDay.choose")}
  data-tauri-drag-region="false"
  {onbeforetoggle}
  {ontoggle}
>
  <div class="top">
    <button class="button turn" type="button" aria-label={t("onThisDay.prevMonth")} title={t("onThisDay.prevMonth")} onclick={() => turn(-1)}>
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m10 3.5-4.5 4.5 4.5 4.5" /></svg>
    </button>
    <span class="month" aria-live="polite">{monthName(at.month, i18n.locale)}</span>
    <button class="button turn" type="button" aria-label={t("onThisDay.nextMonth")} title={t("onThisDay.nextMonth")} onclick={() => turn(1)}>
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m6 3.5 4.5 4.5-4.5 4.5" /></svg>
    </button>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="days" role="group" aria-label={monthName(at.month, i18n.locale)} {onkeydown}>
    {#each days as day (day.day)}
      <button
        type="button"
        class={["day", { today: same(day, today) }]}
        tabindex={same(day, at) ? 0 : -1}
        aria-label={dayLabel(day, i18n.locale)}
        aria-pressed={same(day, value)}
        aria-current={same(day, today) ? "date" : undefined}
        onclick={() => pick(day)}
      >
        {day.day}
      </button>
    {/each}
  </div>
  <button class="button" type="button" onclick={() => pick(today)}>{t("onThisDay.today")}</button>
</div>

<style>
  .opener,
  .turn {
    flex: none;
    min-width: var(--control-height);
    padding-inline: var(--space-2);
  }

  svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .panel {
    position: fixed;
    inset: auto;
    margin: 0;
    padding: var(--space-3);
    color: var(--text);
    background: var(--surface-raised);
    border: var(--border-width) solid var(--border-control);
    border-radius: var(--radius-lg);
  }

  .panel:popover-open {
    display: grid;
    gap: var(--space-3);
  }

  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .month {
    font-weight: var(--font-weight-semibold);
  }

  /* Always as high as a month with 31 days, so nothing jumps while turning. */
  .days {
    display: grid;
    grid-template: repeat(5, var(--control-height)) / repeat(7, var(--control-height));
    gap: var(--space-1);
  }

  .day {
    padding: 0;
    font: inherit;
    font-variant-numeric: tabular-nums;
    color: var(--text);
    background: none;
    border: var(--border-width) solid transparent;
    border-radius: var(--radius);
  }

  .day:hover {
    background: var(--surface-sunken);
  }

  .day.today {
    border-color: var(--border-control);
    font-weight: var(--font-weight-semibold);
  }

  .day[aria-pressed="true"] {
    color: var(--accent-text);
    background: var(--accent);
    border-color: transparent;
  }
</style>
