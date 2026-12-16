CREATE TABLE urunler (
    id INTEGER PRIMARY KEY,
    ad VARCHAR(120),
    fiyat INTEGER
);

SELECT id, ad, fiyat
FROM urunler
WHERE fiyat > 50
ORDER BY fiyat DESC;
