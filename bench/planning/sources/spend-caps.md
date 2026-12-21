# Spend caps per API key

## Goal
Owners set a monthly spend cap on each API key. At 80% of the cap the dashboard shows a warning;
at 100% calls with that key are refused with HTTP 402 until the next month or a higher cap.

## Requirements
1. A cap is a positive amount in USD, or none.
2. The usage page lists keys with spend this month, cap and a bar.
3. Warnings appear on the usage page and by email (email can come later).
4. Arabic and English labels; numbers in the user's locale.

## Out of scope
Per-model caps; team-wide caps.
