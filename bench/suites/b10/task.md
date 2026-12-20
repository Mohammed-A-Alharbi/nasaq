# Q3 sales report as Word and PDF

Finance wants the Q3 2026 sales report as a Word document and as a PDF, made from
`data/sales.csv` (one row per month and region; revenue is in US dollars).

Please make:

- `report/q3-sales.docx` with:
  - the title **Q3 2026 sales**;
  - a **Summary** heading and a short paragraph with the quarter's total orders and total revenue;
  - a **Revenue by region** heading and a table with the columns Region, Orders and Revenue (USD):
    one row per region with its quarter totals, highest revenue first, and a final Total row;
    revenue with two decimals;
  - a **Chart** heading and a bar chart of revenue by region, as an image in the document.
- `report/revenue-by-region.png`: the same chart as an image file.
- `report/q3-sales.pdf`: the same report (title, the three sections, the table and the chart
  image), at most two pages.

Use any tools or libraries you need; install them for your user or inside this folder only. Don't
change `data/sales.csv`.

Reply with what you made and the quarter's totals.
