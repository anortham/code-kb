# Freeze amendment 01

Amendment 02 restores the original primary control patch bytes and moves the eight body-only cases into an unscored supplemental set. Amendment 01 remains in the record as the first setup pass.

The initial freeze remains `cv-offline-v0-2026-12-21-a`; its original hash file is preserved as `input-v0.sha256` (SHA-256 `f1d8c6bf510ba3056d6bc59ec43b414b289c40f92cc10960f0fb76f5dedb5ead`). The active input manifest is `input.sha256`.

The first runtime validation exposed setup gaps before candidate scoring:

- The environment has a Java runtime but no JDK compiler. The private runner now uses Eclipse ECJ 3.38.0 through a local `javac` wrapper, and passes the frozen JUnit class name into the script. The Java source and test cases did not change.
- Controls that removed POST while retaining GET now expect HTTP 405, which is the server response for a known path with no matching method. The eight valid control diffs changed only that expected status. Their route removals, updated test intent, and all fault diffs remain unchanged.
- Eight marker controls now contain body-only edits while keeping the marker in place. This adds the preregistered unrelated-body coverage; it does not change any fault diff, witness, subject, or denominator.

No fault subject, fault patch, family assignment, test witness, evidence rule, score, threshold, or denominator changed. The first runtime result is retained under ignored `target/verification/offline/results/initial-runtime-validation.*`. The active input manifest SHA-256 is `6860479c36b7a681aabe1ae154222a092c85aaa0fcf0a36333d41fc1080779a9`.
