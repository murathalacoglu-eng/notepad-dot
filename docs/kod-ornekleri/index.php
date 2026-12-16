<!doctype html>
<html lang="tr">
<head>
    <meta charset="utf-8">
    <title>Notepad. · Kod denemesi</title>
    <style>
        body { background: #f1f5f9; color: #143350; }
        .price { color: rgb(18, 130, 94); }
    </style>
</head>
<body>
<?php
function toplam($fiyat, $adet) {
    return $fiyat * $adet;
}

$tutar = toplam(149, 3);
echo "<p class='price'>$tutar TL</p>";
?>
<script>
function göster(tutar) {
    return tutar + " TL";
}
</script>
</body>
</html>
