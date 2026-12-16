use super::backend;

/// Whether a `<table>` lays out its `<caption>`. Blitz skips it, so `Table`
/// draws the caption before the table there instead.
pub(crate) fn lays_out_captions() -> bool {
    backend::LAYS_OUT_CAPTIONS
}

/// Whether a `width: 100%` table still widens to its content's minimum. Blitz
/// holds it and its cells overflow, so `Table` takes `min-width: 100%` there.
pub(crate) fn widens_sized_tables() -> bool {
    backend::WIDENS_SIZED_TABLES
}

/// Whether a sticky `<thead>` sticks. Blitz's doesn't, so a `Table` with
/// column groups sticks only its last header row there.
pub(crate) fn sticks_table_heads() -> bool {
    backend::STICKS_TABLE_HEADS
}

/// Whether a `transform` or `box-shadow` on a `<tr>` paints. Blitz's `tr` has no
/// box, so a `Table` moves a dragged row's cells and rings a focused row's there instead.
pub(crate) fn moves_table_rows() -> bool {
    backend::MOVES_TABLE_ROWS
}

/// Whether a `<td>` in a `role="grid"` table reads as a grid cell. Blitz's
/// accessibility tree maps it to a plain cell, so `Table` writes the role there.
pub(crate) fn infers_grid_cells() -> bool {
    backend::INFERS_GRID_CELLS
}
