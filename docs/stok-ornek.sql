-- Notepad. | Yeni, boş SQLite dosyasında çalıştırın.
-- Run once in a new, empty SQLite database.
CREATE TABLE urunler (
    id INTEGER PRIMARY KEY,
    urun VARCHAR(60) NOT NULL,
    stok INTEGER NOT NULL CHECK (stok >= 0)
);

INSERT INTO urunler (id, urun, stok) VALUES
    (101, 'Defter', 18),
    (102, 'Kalem', 42),
    (103, 'Silgi', 24);

SELECT id, urun, stok FROM urunler ORDER BY id;
