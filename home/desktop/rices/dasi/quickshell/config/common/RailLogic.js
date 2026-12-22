.pragma library

function isoWeek(date) {
    var day = new Date(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()));
    day.setUTCDate(day.getUTCDate() + 4 - (day.getUTCDay() || 7));
    return Math.ceil(((day - Date.UTC(day.getUTCFullYear(), 0, 1)) / 86400000 + 1) / 7);
}

// firstDay is 0 for Sunday through 6 for Saturday.
function monthWeeks(year, month, firstDay, today) {
    var start = new Date(year, month, 1);
    start.setDate(1 - (start.getDay() - firstDay + 7) % 7);
    var weeks = [];
    while (weeks.length < 6) {
        var days = [];
        for (var i = 0; i < 7; i++) {
            var date = new Date(start.getFullYear(), start.getMonth(), start.getDate() + weeks.length * 7 + i);
            days.push({
                day: date.getDate(),
                inMonth: date.getMonth() === month,
                today: date.getFullYear() === today.getFullYear() && date.getMonth() === today.getMonth() && date.getDate() === today.getDate()
            });
        }
        if (weeks.length >= 4 && !days[0].inMonth) break;
        var thursday = new Date(start.getFullYear(), start.getMonth(), start.getDate() + weeks.length * 7 + (4 - firstDay + 7) % 7);
        weeks.push({ week: isoWeek(thursday), days: days });
    }
    return weeks;
}

// Local noon keeps movement over daylight saving boundaries on the intended day.
function shiftMonth(date, delta) {
    const year = date.getFullYear(), month = date.getMonth() + delta;
    const last = new Date(year, month + 1, 0).getDate();
    return new Date(year, month, Math.min(last, date.getDate()), 12);
}
