# Thor Design System: Ember

> Source of truth for every page. A file at `design-system/thor/pages/<page>.md` overrides this one for that page only; read it first when it exists.

## Direction

Modern, minimal, energizing. Dark slate surfaces, one loud color (energy orange), big condensed uppercase headlines, generous spacing. Built for an iPad at arm's length mid-workout: large targets, high contrast, nothing decorative that carries no meaning.

- One primary action per screen, and it is the orange button.
- Orange means action or emphasis. Green means positive status. Red means error. No other uses.
- Dark mode only. Templates use semantic tokens, never hex values, so a second mode is a token change.

## Stack

- Tera templates in `assets/views/`, each extending `layouts/base.html`. Partials start with `_`.
- Tailwind CSS v4.3.5, standalone CLI at `bin/tailwindcss` (not committed). Tokens and component classes live in `assets/css/app.css`; the built file `assets/static/css/app.css` is committed.
- Rebuild after changing any template or `app.css`: `bin/tailwindcss -i assets/css/app.css -o assets/static/css/app.css --minify`. Add `--watch` while developing.
- Turbo 8 and the fonts load from CDNs in the layout.
- Copy lives in `assets/i18n/en-US/main.ftl` and is rendered with `t(key="...", lang="en-US")`.

## Color tokens

Defined in `@theme` in `assets/css/app.css`. Tailwind's default palette is removed (`--color-*: initial`), so `bg-blue-500` and friends do not exist. Add a token here before using a new color.

| Token | Hex | Utilities | Use | Contrast |
|---|---|---|---|---|
| `background` | `#1F2937` | `bg-background` | Page | |
| `surface` | `#161E2B` | `bg-surface` | Recessed panels, hero | |
| `card` | `#313742` | `bg-card` | Raised blocks | |
| `muted` | `#37414F` | `bg-muted` | Hover fill, skeletons | |
| `foreground` | `#F8FAFC` | `text-foreground` | Primary text | 14.0 on background, 16.0 on surface, 11.4 on card |
| `muted-foreground` | `#CBD5E1` | `text-muted-foreground` | Secondary text, labels | 9.9 on background, 8.1 on card |
| `primary` | `#F97316` | `bg-primary`, `text-primary` | Primary action, emphasis | 5.2 on background, 6.0 on surface |
| `primary-hover` | `#FB923C` | `hover:bg-primary-hover` | Primary button hover | |
| `on-primary` | `#0F172A` | `text-on-primary` | Text on primary | 6.4 on primary |
| `accent` | `#22C55E` | `bg-accent`, `text-accent` | Positive status, progress | 6.4 on background |
| `on-accent` | `#0F172A` | `text-on-accent` | Text on accent | 7.8 on accent |
| `border` | `#374151` | `border-border` | Decorative dividers only (1.4 on background) | |
| `input` | `#18212F` | `bg-input` | Field fill | |
| `input-border` | `#7C8798` | `border-input-border` | Field and ghost-button boundary | 4.0 on background, 4.5 on input |
| `destructive` | `#EF4444` | `bg-destructive` | Destructive button fill | |
| `on-destructive` | `#000000` | `text-on-destructive` | Text on destructive | |
| `destructive-foreground` | `#F87171` | `text-destructive-foreground`, `border-destructive-foreground` | Error text and borders on dark | 5.3 on background |
| `ring` | `#F97316` | `outline-ring`, `ring-ring/30` | Focus | 5.2 on background |

Text needs 4.5:1, control boundaries and meaningful icons 3:1. `border` fails 3:1 on purpose: never use it as the only edge of a control.

## Typography

Barlow Condensed (600, 700) for display, Barlow (400, 500, 600) for everything else, from Google Fonts.

| Role | Classes | Result |
|---|---|---|
| Display | `display text-6xl lg:text-[6.5rem]` | Condensed 700, uppercase, line-height 0.92 |
| Page title | `heading text-5xl` | Condensed 700, uppercase, 48px |
| Section title | `heading text-3xl` | Condensed 700, uppercase, 30px |
| Lead | `text-lg` | Barlow 400, 18px |
| Body | (default) | Barlow 400, 16px / 24px |
| Label | `label` | Barlow 600, 14px, muted-foreground |
| Button | (in `btn`) | Condensed 700, uppercase, 20px, wide tracking |

Uppercase comes from the class; write copy in sentence case. Body text never goes below 16px, and field text is 18px so iOS does not zoom on focus.

## Spacing and layout

- Tailwind's spacing scale only (4px base). No arbitrary pixel values.
- Page gutters: `px-6`, `sm:px-10`, wide panes `lg:px-14` to `lg:px-16`.
- Breakpoints: base is a phone, `sm` (640px) widens gutters, `lg` (1024px) is iPad landscape and the only point where layouts go multi-column. iPad portrait gets the stacked layout.
- Full-height pages use `min-h-dvh`, never `h-screen`.
- Reading and form columns are capped (`max-w-md` for forms, `max-w-3xl` for content).

## Shape and elevation

- `rounded-control` (10px) on fields, buttons and alerts. `rounded-full` on dots and pills. Nothing else.
- No shadows. Depth comes from the three surfaces: `surface` (recessed), `background`, `card` (raised).

## Components

Classes are defined under `@layer components` in `assets/css/app.css`. Utilities placed beside them win, so `btn btn-ghost h-12 text-lg` is the way to make a compact button.

| Class | What it is |
|---|---|
| `display` | Hero headline style |
| `heading` | Page and section titles |
| `label` | Field label, always tied to its field with `for` |
| `input` | 56px field, 1.5px border, primary border plus 4px ring on focus, red border when `aria-invalid="true"` |
| `btn` | Base button: 56px, condensed uppercase, visible focus outline, dimmed when `disabled` |
| `btn-primary` | Orange fill. One per screen |
| `btn-ghost` | Outlined secondary action |
| `alert-error` | Error message block: icon plus text, `role="alert"` |

Controls are 56px tall (`h-14`); 48px (`h-12`) is the compact size and the minimum. Icon-only buttons are at least 48px square.

## Icons and imagery

- Icons are inline SVG with Lucide geometry: `viewBox="0 0 24 24"`, `fill="none"`, `stroke="currentColor"`, stroke width 2 (1.75 inside fields), `size-5`.
- An icon beside text gets `aria-hidden="true"`. An icon-only button gets an `aria-label`.
- No emoji as icons. No raster images: illustrations are SVG files in `assets/static/images/`, drawn with the token hex values.
- Decorative images use `alt=""`.
- The mark is `logo-mark.svg`: a cat head with a bolt. Keep its proportions and its two colors.

## Motion

- `transition-colors duration-200` on interactive elements, always paired with `motion-reduce:transition-none`.
- Hover and press change color only. Nothing moves or resizes.
- No looping or autoplaying animation, except `motion-safe:animate-pulse` on a skeleton that stands in for content being generated.

## Forms

- A visible `label` for every field. Placeholders are not labels.
- Set `autocomplete`, and never block paste or password managers.
- Success answers with a `303` redirect. Failure answers `422` and re-renders the form with the entered values (never passwords).
- Errors are text plus an icon, never color alone. Mark fields with `aria-invalid="true"` and point `aria-describedby` at the message.
- Give the submit button `data-turbo-submits-with` so it shows progress while Turbo disables it.

## Live data (Turbo)

Turbo Drive is on for every page.

- A region that updates gets a stable kebab-case `id` and its own partial (`_name.html`). The page includes the partial; updates re-render the same partial.
- Build updates with `loco_rs::controller::turbo::TurboStream` (`replace`, `update`, `append`, `prepend`, `remove`) and `.render(&v, "<partial>", data)`. Never hand-write `<turbo-stream>` markup.
- A form handler takes the `TurboStreamRequest` extractor and answers with a stream when it is true, with a full page or redirect otherwise.
- Server push uses `Broadcaster` and `<turbo-stream-source src="...">`. It is not wired yet: the first page that needs it inserts `Broadcaster::default()` into `ctx.shared_store` in `Hooks::after_context` and serves `.sse("<stream>")` on a signed-in route. Broadcasts stay inside one process, so work that pushes must run in the server process.

## Accessibility checklist

- Text contrast 4.5:1, control boundaries 3:1 (see the token table).
- Every interactive element is a native `button`, `a` or form control with a visible focus state.
- Touch targets at least 44px, 56px by default.
- One `h1` per page; headings in order.
- Works at 390px, 820px and 1180px wide with no horizontal scroll.
- Honors `prefers-reduced-motion`.

## Voice

Short, direct, second person. A coach who expects you to show up and never shames you for yesterday. "Show up today." "Pick up where you left off."
