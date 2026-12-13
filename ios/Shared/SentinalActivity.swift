// The Live Activity's type, compiled into the app (which starts and updates it)
// and the widget extension (which draws it). Its content is `LiveSummary`.

import ActivityKit
import SentinalKit

struct SentinalActivity: ActivityAttributes {
    typealias ContentState = LiveSummary

    /// The control's host, for the footer ("sentinal-control-one").
    let control: String
}
