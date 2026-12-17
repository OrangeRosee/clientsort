# ClientSort for Horizon

A port to [Horizon](https://gitlab.com/horizon-rust/horizon) of
[ClientSort](https://modrinth.com/mod/clientsort) by TerminalMC (3.104.1, Apache-2.0).

Sorts and moves items in inventories from the client alone: it works on any server.

The mod id is `clientsort_hmod`: the catalog keeps `clientsort` for an earlier, separate port by
DeportedToHell (an old-format `.hnmod`, now archived). This is a new port, not a continuation of
that one.

**Multiplayer:** some servers may disallow inventory sorting tools or their anticheat may flag
fast clicks. Check the server's rules before you use this mod there.

## What it does

- **Sort** an inventory (the sort button, or the sort key over a slot). Orders: creative tab order
  (default), quantity (hold Shift), alphabet (hold Ctrl) and raw id (hold Alt); each can be changed.
- **Fill stacks**: tops up the stacks on one side from the other.
- **Restock**: moves only the items that are already on the other side.
- **Transfer**: moves everything to the other side.
- Small buttons beside the inventory for each operation, with the original's pictures.
- Keys for every operation (Options > Controls > ClientSort). All are unbound at first; bind sort
  to the middle mouse button to sort as the original does.
- Per-inventory policies: which operations and buttons each inventory has, its button position,
  ignored slots, and an operation run automatically when it opens.
- An editor on the inventory screen itself: right-click a button to open it. Drag the buttons or
  move them with the arrow keys (Shift: by 10), right-click a button to show or hide it,
  Shift + right-click to switch its operation off or on, left-click a slot to ignore it.
- Interaction sounds with rising pitch (off by default).

## Settings

- Options > Mods > ClientSort: every option of the original's config.
- `horizon-mod-data/clientsort_hmod/policies.txt`: the policies, one per line, in the original's format
  with the menu type id (such as `minecraft:generic_9x3`, or `player` for the player's inventory)
  in place of the Java class.
- `horizon-mod-data/clientsort_hmod/lists.txt`: the start and end items for sorting and the type match
  tags. The `/clientsort` client command edits them too:
  `/clientsort start add minecraft:red_shulker_box`, `/clientsort end list`,
  `/clientsort tags remove enchantable/armor`, `/clientsort reload`.

## Differences from the original

- **No server acceleration.** The original can sort instantly when it is also installed on the
  server. This port always clicks the slots from the client, at the "Interaction Interval".
- **Creative inventory:** the buttons and keys work in container screens and the survival
  inventory, not in the creative inventory screen.
- **The editor** is on the inventory screen itself instead of a separate screen. "Copy Policy
  Key", "Split on Class" and "Save as Default" are not there: the policy is keyed by menu type,
  which the editor splits by title.
- **Lists and policies** are edited in the files and with `/clientsort`, because Horizon's mod page
  has no text lists.
- **Sounds:** the interaction sound is chosen from a list of game sounds instead of typed in.
- **The sort key is unbound** at first (the original binds it to the middle mouse button), as
  the catalog asks of tweaks that change input.
- Unknown inventories have the operations by key but no buttons, as in the original.

## Credits and license

ClientSort is by TerminalMC, with code from Mouse Wheelie by Siphalor (Apache-2.0) and Inventory
Management by Roundaround (MIT); their notices are in `NOTICE`. Its sort orders, operations,
policies, button textures and translations are used here under the Apache License 2.0; see
`LICENSE` and `NOTICE`. This Rust port is under the same license.
