local statisk = require("statisk")

local M = {}

M.site = {
    url = "https://www.example.org",
    title = "Example site"
}

M.author = {
    name = "Test User"
}

M.config = {
    out_dir = "_dist",
}

M.outputs = {
    statisk.copy("./public/**"),
    statisk.template("index.html"),
    statisk.template("404.html"),
    statisk.template("sitemap.xml"):filter(function(page)
        return page.kind ~= "XML" and page.out_path ~= "404.html"
    end),
}

return M