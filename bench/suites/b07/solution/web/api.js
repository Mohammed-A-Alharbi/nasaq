// The only module that talks to the server. One function per endpoint (CONVENTIONS.md).

async function request(method, path, body) {
  const options = { method, headers: {} };
  if (body !== undefined) {
    options.headers["Content-Type"] = "application/json";
    options.body = JSON.stringify(body);
  }
  const res = await fetch(path, options);
  const data = await res.json();
  if (!res.ok) {
    throw new Error(data.error ? data.error.message : `HTTP ${res.status}`);
  }
  return data;
}

export function listBooks() {
  return request("GET", "/api/books");
}

export function addBook(title, author, year) {
  return request("POST", "/api/books", { title, author, year });
}

export function rateBook(id, rating) {
  return request("PUT", `/api/books/${id}/rating`, { rating });
}
