
// Fetches a URL and calls callback with the response text, or with null if the request fails
function httpGetAsync(theUrl, callback) {
    fetch(theUrl)
        .then((response) => (response.ok ? response.text() : null), () => null)
        .then(callback);
}
