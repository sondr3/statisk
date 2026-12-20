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
    browsers = { "defaults" },
    source_maps = true,
    highlight = { theme = "github_light", dark_theme = "github_dark" },
}

M.data = {
    author = "Test User",
    links = require("data.links"),
}

local function is_post(page)
    return page.dir == "posts"
end

local function newest_first(pages)
    table.sort(pages, function(a, b)
        return (a.created or "") > (b.created or "")
    end)
    return pages
end

local function by_tag(pages)
    local tags, tagged = {}, {}
    for _, page in ipairs(newest_first(pages)) do
        for _, tag in ipairs(page.extra.tags or {}) do
            if not tagged[tag] then
                tagged[tag] = {}
                table.insert(tags, tag)
            end
            table.insert(tagged[tag], page)
        end
    end

    local outputs = {}
    for _, tag in ipairs(tags) do
        table.insert(outputs, {
            out = "tags/" .. statisk.slug(tag) .. "/index.html",
            title = "Tagged " .. tag,
            pages = tagged[tag],
            context = { tag = tag },
        })
    end
    return outputs
end

local function paginate(pages)
    local per_page = 2
    newest_first(pages)

    local outputs = {}
    local last = math.ceil(#pages / per_page)
    for number = 1, last do
        local first = (number - 1) * per_page + 1
        table.insert(outputs, {
            out = number == 1 and "blog/index.html" or ("blog/" .. number .. "/index.html"),
            pages = { table.unpack(pages, first, first + per_page - 1) },
            context = { number = number, last = last },
        })
    end
    return outputs
end

M.outputs = {
    statisk.copy("./public/**"),
    statisk.copy("LICENSE.txt"):out("meta"),
    statisk.template("index.html"),
    statisk.template("404.html"),
    statisk.template("projects.html"):filter(function(page)
        return page.dir == "projects" and page.extra.language == "Rust"
    end),
    statisk.template("blog.html"):filter(is_post):each(paginate),
    statisk.template("tag.html"):filter(is_post):each(by_tag),
    statisk.template("feed.xml")
        :out("feeds/posts.xml")
        :filter(is_post)
        :watch("content/posts/*.typ"),
    statisk.template("sitemap.xml"):filter(function(page)
        return page.kind ~= "XML" and page.out_path ~= "404.html"
    end),
}

return M
