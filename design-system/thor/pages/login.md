# Login page overrides

> Overrides `design-system/thor/MASTER.md` for `/login` only. Anything not listed here follows the Master.

## Layout

- From `lg`: two panes, hero on `surface` (`1.1fr`) and form on `background` (`1fr`).
- Below `lg`: stacked. The hero shrinks to the brand row and the headline at `text-6xl`; the illustration and tagline are hidden. The form column is centered and capped at `max-w-md`.

## Content

- The hero headline is a `<p class="display">`, not a heading. The page `h1` is "Sign in".
- `login-hero.svg` is decorative (`alt=""`).
- Fields: email, password with a show/hide toggle, one primary button. Nothing else.
- No registration link: there is one account, created with `cargo loco task user:create`.
- No "forgot password" link until a reset page exists.

## Errors

- One alert above the fields. It never says which of the two fields was wrong.
- Both fields get `aria-invalid="true"`. The email is kept; the password is cleared and focused.
- Delivered as a Turbo Stream that replaces `#sign-in-form`, with status `422`.

## After sign-in

- Always lands on `/`. The `return_to` parameter is ignored for now.
