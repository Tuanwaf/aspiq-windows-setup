pragma Singleton

import QtQuick
import Yasb
import Yasb.Common

// Public holidays of the country in Windows' regional format, for the calendars, from Nager.Date (date.nager.at):
// only the country's code and the year are sent. Each year is fetched once and kept in the theme's data folder. Only the
// ones for the whole country; Nager.Date has regional ones for a few countries only
QtObject {
    id: holidays

    // "pt_BR" is BR
    readonly property string country: (Qt.locale().name.split("_")[1] ?? "").toUpperCase()
    readonly property DataFolder dataFolder: DataFolder {}
    readonly property string file: dataFolder.file("holidays.json")
    // Each holiday's name by its date, "yyyy-MM-dd", for the years read
    property var names: ({})
    // The years asked for, so each is read once
    property var asked: ({})

    function nameOn(day: date): string {
        return names[Qt.formatDate(day, "yyyy-MM-dd")] ?? ""
    }

    // This month's holidays, as { day, name }, in order
    function inMonth(year: int, month: int): var {
        const prefix = `${year}-${String(month + 1).padStart(2, "0")}-`
        return Object.keys(names).filter(key => key.startsWith(prefix)).sort()
            .map(key => ({ day: parseInt(key.slice(8)), name: names[key] }))
    }

    function cache(): var {
        try {
            return JSON.parse(FileStore.read(file) || "{}")
        } catch (error) {
            return {}
        }
    }

    function add(list: var) {
        const next = Object.assign({}, names)
        for (const holiday of list)
            next[holiday.date] = holiday.name
        names = next
    }

    // Reads a year's holidays, from the cache or Nager.Date; a calendar calls it for the year it shows
    function load(year: int) {
        const key = `${country}-${year}`
        if (country.length !== 2 || asked[key])
            return
        asked[key] = true
        const kept = cache()[key]
        if (kept) {
            add(kept)
            return
        }
        const request = new XMLHttpRequest()
        request.onreadystatechange = () => {
            if (request.readyState !== XMLHttpRequest.DONE)
                return
            // Offline: asked again the next time a calendar shows this year
            if (request.status === 0 || request.status >= 500) {
                delete asked[key]
                return
            }
            let list = []
            // 204 or 404 for a country Nager.Date doesn't have: kept empty, so it isn't asked again
            if (request.status === 200) {
                try {
                    list = JSON.parse(request.responseText).filter(holiday => holiday.global)
                        .map(holiday => ({ date: holiday.date, name: holiday.localName || holiday.name }))
                } catch (error) {
                    delete asked[key]
                    return
                }
            }
            add(list)
            const fresh = cache()
            fresh[key] = list
            FileStore.write(file, JSON.stringify(fresh))
        }
        request.open("GET", `https://date.nager.at/api/v3/PublicHolidays/${year}/${country}`)
        request.send()
    }
}
