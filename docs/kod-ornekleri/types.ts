interface Product {
    title: string;
    price: number;
}

function total(item: Product, qty: number): number {
    return item.price * qty;
}
