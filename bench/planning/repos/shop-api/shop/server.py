"""HTTP entry point: routes requests to the handlers."""
from http.server import BaseHTTPRequestHandler, HTTPServer
from shop.handlers import orders, products, auth

ROUTES = {"/orders": orders, "/products": products, "/login": auth}
