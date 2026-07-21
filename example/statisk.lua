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
    statisk.copy("./public/**")
}

return M