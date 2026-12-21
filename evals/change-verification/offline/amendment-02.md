# Freeze amendment 02

This amendment preserves the original primary fault and control patch bytes. Before changing the runner, every one of the 24 fault patch hashes and 48 valid-control patch hashes was checked against `input-v0.sha256`: 24/24 and 48/48 match.

- The HTTP status repair now runs only in the temporary test checkout, after the CLI output is captured. It changes the valid route-control assertion from 404 to 405 so the test reflects the retained route with a different method. The frozen patch bytes and the CLI's scored diff remain unchanged.
- The eight body-only controls from amendment 01 are now a separate supplementary stress set. They are reported separately and do not enter the primary 24-fault/48-control thresholds.
- The ECJ 3.38.0 compiler fallback and Java test-class environment mapping remain runner setup only. The Java source inputs and test commands are unchanged.

No primary fault subject, fault patch, valid-control patch, family assignment, test witness, evidence rule, score, threshold, or denominator changed. The amended private-input set and supplement have a new active hash manifest; `input-v0.sha256` and amendment 01's manifest remain preserved.
