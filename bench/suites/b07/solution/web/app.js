import { addBook, listBooks, rateBook } from "./api.js";

// Builds an element with text children only (never innerHTML with data).
function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v);
  }
  for (const child of children) {
    node.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
  return node;
}

function showStatus(text) {
  document.getElementById("status").textContent = text;
}

function ratingPicker(book) {
  const select = el(
    "select",
    { "aria-label": `Rating for ${book.title}`, onchange: (event) => rate(book.id, event.target.value) },
    el("option", { value: "" }, "Not rated"),
    ...[1, 2, 3, 4, 5].map((n) => el("option", { value: String(n) }, "★".repeat(n))),
  );
  select.value = book.rating === null ? "" : String(book.rating);
  return select;
}

async function rate(id, value) {
  try {
    await rateBook(id, value === "" ? null : Number(value));
    showStatus("");
    await render();
  } catch (err) {
    showStatus(err.message);
  }
}

function bookItem(book) {
  const meta = book.year === null ? book.author : `${book.author}, ${book.year}`;
  return el(
    "li",
    { "data-id": book.id },
    el("strong", {}, book.title),
    el("span", { class: "meta" }, meta),
    ratingPicker(book),
  );
}

async function render() {
  const list = document.getElementById("books");
  const books = await listBooks();
  list.replaceChildren(...books.map(bookItem));
}

document.getElementById("add").addEventListener("submit", async (event) => {
  event.preventDefault();
  const form = event.target;
  const year = form.year.value === "" ? null : Number(form.year.value);
  try {
    await addBook(form.title.value, form.author.value, year);
    form.reset();
    showStatus("");
    await render();
  } catch (err) {
    showStatus(err.message);
  }
});

render().catch((err) => showStatus(err.message));
