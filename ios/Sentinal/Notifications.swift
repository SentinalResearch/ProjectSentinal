// iPhone notifications (4.N): the control sends them through Apple (APNs) once this iPhone
// registers its device token. A push carries the Machine, the terminal's name and what
// happened, plus a `route` (Machine, Session, Event); never output or the question's text.
// A WAITING push offers y / n, which need the iPhone unlocked (Face ID) and answer only
// the question that was asked: a newer one refuses them and nothing is typed.

import SwiftUI
import UIKit
import UserNotifications
import SentinalKit

final class AppDelegate: NSObject, UIApplicationDelegate, @preconcurrency UNUserNotificationCenterDelegate {
    @MainActor let store = AppStore()
    @MainActor let push = PushNotifications()

    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        UNUserNotificationCenter.current().delegate = self
        MainActor.assumeIsolated {
            push.store = store
            store.onSignedOut = { [push] credentials in push.signedOut(credentials) }
            push.installCategories()
            push.sync()
        }
        return true
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        MainActor.assumeIsolated { push.didRegister(deviceToken) }
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        MainActor.assumeIsolated { push.status = .failed(error.localizedDescription) }
    }

    @MainActor
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async
        -> UNNotificationPresentationOptions {
        [.banner, .list, .sound]
    }

    @MainActor
    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        guard let route = PushRoute(userInfo: response.notification.request.content.userInfo) else { return }
        let key = SessionKey(machineId: route.machineId, sessionId: route.sessionId)
        switch response.actionIdentifier {
        case PushNotifications.answerYes: await push.answer("y", route: route, title: response.notification.request.content.title)
        case PushNotifications.answerNo: await push.answer("n", route: route, title: response.notification.request.content.title)
        case UNNotificationDefaultActionIdentifier: store.requestOpen(key)
        default: break
        }
    }
}

@MainActor
@Observable
final class PushNotifications {
    enum Status: Equatable {
        case off
        case asking
        case denied
        case on
        case notSetUp
        case failed(String)
    }

    static let answerYes = "SENTINAL_ANSWER_Y"
    static let answerNo = "SENTINAL_ANSWER_N"

    var status: Status = .off
    @ObservationIgnored weak var store: AppStore?

    private var enabled: Bool { UserDefaults.standard.object(forKey: "settings.notifications") as? Bool ?? true }
    private var lockScreenAnswers: Bool { UserDefaults.standard.bool(forKey: "settings.lockScreenAnswers") }
    @ObservationIgnored private var registering = false

    /// y / n on a WAITING notification, only when the owner turned lock-screen answers on.
    /// `.authenticationRequired`: iOS asks for Face ID (or the passcode) before the app runs.
    func installCategories() {
        let actions = lockScreenAnswers ? [
            UNNotificationAction(identifier: Self.answerYes, title: "Answer y", options: [.authenticationRequired]),
            UNNotificationAction(identifier: Self.answerNo, title: "Answer n", options: [.authenticationRequired]),
        ] : []
        let waiting = UNNotificationCategory(identifier: PushRoute.waitingCategory, actions: actions, intentIdentifiers: [])
        UNUserNotificationCenter.current().setNotificationCategories([waiting])
    }

    /// Registers this iPhone with the control while signed in with notifications on, and
    /// takes it off the control's list when they are turned off. Safe to call often.
    func sync() {
        guard let store, store.mode == .live, let credentials = store.credentials else {
            status = .off
            return
        }
        guard enabled else {
            forget(credentials)
            status = .off
            return
        }
        guard !registering else { return }
        registering = true
        status = .asking
        Task {
            defer { registering = false }
            let center = UNUserNotificationCenter.current()
            var settings = await center.notificationSettings()
            if settings.authorizationStatus == .notDetermined {
                _ = try? await center.requestAuthorization(options: [.alert, .sound, .badge])
                settings = await center.notificationSettings()
            }
            guard [.authorized, .provisional, .ephemeral].contains(settings.authorizationStatus) else {
                status = .denied
                return
            }
            UIApplication.shared.registerForRemoteNotifications()
        }
    }

    /// iOS gave this iPhone's token: hand it to the control (idempotent there).
    func didRegister(_ token: Data) {
        guard enabled, let store, store.mode == .live, let credentials = store.credentials else { return }
        let client = ControlClient(base: credentials.base)
        let label = DeviceName.make(UIDevice.current.name, fallback: UIDevice.current.model)
        Task {
            do {
                let id = try await client.registerPushDevice(token: token, label: label, token: credentials.token)
                guard store.credentials == credentials else { return }
                UserDefaults.standard.set(id, forKey: Self.deviceKey(credentials.base))
                status = .on
            } catch SentinalError.pushNotConfigured {
                status = .notSetUp
            } catch {
                status = .failed((error as? LocalizedError)?.errorDescription ?? "The control could not be reached")
            }
        }
    }

    /// Takes this iPhone off the control's notification list (best effort).
    @discardableResult
    func forget(_ credentials: Credentials) -> Task<Void, Never>? {
        let key = Self.deviceKey(credentials.base)
        guard let id = UserDefaults.standard.string(forKey: key) else { return nil }
        UserDefaults.standard.removeObject(forKey: key)
        let client = ControlClient(base: credentials.base)
        return Task { try? await client.removePushDevice(id: id, token: credentials.token) }
    }

    /// Signed out: the control may still hold the token (an expired sign-in can't remove it),
    /// so ask Apple to retire it too; the control drops a token Apple calls gone.
    func signedOut(_ credentials: Credentials?) -> Task<Void, Never>? {
        let removal = credentials.flatMap { forget($0) }
        UIApplication.shared.unregisterForRemoteNotifications()
        status = .off
        return removal
    }

    /// Answers the question a notification asked, and only that one.
    func answer(_ text: String, route: PushRoute, title: String) async {
        guard let store, let credentials = store.credentials ?? Keychain.load(), !credentials.expired else {
            await tell("Not sent", "Sign in to Sentinal again to answer.")
            return
        }
        let key = SessionKey(machineId: route.machineId, sessionId: route.sessionId)
        let client = ControlClient(base: credentials.base)
        do {
            let control = try await store.controlMachineId(client: client, token: credentials.token)
            try await client.answer(text, eventId: route.eventId, sessionId: key.sessionId, machineId: key.machineId,
                                    controlMachineId: control, token: credentials.token)
        } catch SentinalError.promptChanged {
            await tell("Not sent to \(title)", "The question changed. Open Sentinal to see the new one.")
        } catch SentinalError.notWaiting {
            await tell("Not sent to \(title)", "It isn't waiting for an answer any more.")
        } catch is AnswerUnsupported {
            await tell("Not sent to \(title)", "Update Sentinal on that Machine to answer from a notification.")
        } catch {
            await tell("Not sent to \(title)", (error as? LocalizedError)?.errorDescription ?? "The control could not be reached.")
        }
    }

    private func tell(_ title: String, _ body: String) async {
        let content = UNMutableNotificationContent()
        content.title = title
        content.body = body
        let request = UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil)
        try? await UNUserNotificationCenter.current().add(request)
    }

    private static func deviceKey(_ base: URL) -> String { "push.device.\(base.absoluteString)" }
}
