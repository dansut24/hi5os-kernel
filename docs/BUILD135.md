# Build 135 — correct Wasmi stack configuration API

Build 134 failed UEFI compilation with 11 E0616 private-field errors in src/webjs.rs. Compute stack slots and recursion budgets locally and construct StackLimits using the pinned Wasmi public constructor. Diagnostics and self-tests use the same local tuple, not private fields. Preserve Build 134 navigation, execution deadlines, fuel limits, cancellation and qualification fixtures. No production changes. Build 133 remains last green baseline; Google search results remain unqualified.
