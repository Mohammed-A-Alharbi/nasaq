# Sources

- https://www.crockford.com/base32.html: Douglas Crockford's Base32 spec: the alphabet, the decode
  aliases (O to 0; I and L to 1; any case), hyphens ignored, and the check symbol (value modulo 37,
  with `*~$=U` for 32 to 36).
- https://en.wikipedia.org/wiki/Damm_algorithm: the Damm algorithm's operation table and the worked
  example (572 has check digit 4).
