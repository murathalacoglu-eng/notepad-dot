(login => {
    if (window !== window.top || location.origin !== login[0] || location.protocol !== 'https:') return false
    const editable = el => !el.disabled && !el.readOnly && el.getClientRects().length && getComputedStyle(el).visibility === 'visible'
    const passwords = [...document.querySelectorAll('input[type="password"]')].filter(editable)
    if (passwords.length !== 1 || passwords[0].autocomplete.includes('new-password')) return false
    const field = passwords[0]
    if (field.form && new URL(field.form.action, location.href).origin !== login[0]) return false
    const fields = [...document.querySelectorAll('input')].filter(el => el.form === field.form &&
        ['text', 'email', 'tel'].includes(el.type) && editable(el) && (el.compareDocumentPosition(field) & 4))
    const username = fields.find(el => el.autocomplete.includes('username')) || (fields.length === 1 ? fields[0] : null)
    const set = (el, text) => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, text)
        el.dispatchEvent(new Event('input', { bubbles: true }))
        el.dispatchEvent(new Event('change', { bubbles: true }))
    }
    if (username && login[1]) set(username, login[1])
    if (!field.isConnected || field.type !== 'password' || !editable(field) || location.origin !== login[0]) return false
    set(field, login[2])
    return true
})
