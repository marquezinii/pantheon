import XCTest

@testable import Pantheon

@MainActor
final class SettingsStoreTests: XCTestCase {
  private var suiteName: String!
  private var defaults: UserDefaults!

  override func setUp() {
    super.setUp()
    suiteName = "SettingsStoreTests.\(UUID().uuidString)"
    defaults = UserDefaults(suiteName: suiteName)
    defaults.removePersistentDomain(forName: suiteName)
  }

  override func tearDown() {
    defaults.removePersistentDomain(forName: suiteName)
    defaults = nil
    suiteName = nil
    super.tearDown()
  }

  func testRecentServersAreDedupedAndCapped() {
    let store = SettingsStore(defaults: defaults)
    for host in ["a", "b", "c", "d", "e", "f", "c"] {
      store.rememberRecentServer(URL(string: "https://\(host).example.com")!)
    }

    XCTAssertEqual(store.recentServers.count, 5)
    XCTAssertEqual(store.recentServers.first, "https://c.example.com")
    XCTAssertFalse(store.recentServers.contains("https://a.example.com"))
  }

  func testProtocolGrantsAreScopedByOrigin() {
    let store = SettingsStore(defaults: defaults)
    store.allowProtocol("vscode", from: "https://one.example.com")

    XCTAssertTrue(store.isProtocolAllowed("vscode", from: "https://one.example.com"))
    XCTAssertFalse(store.isProtocolAllowed("vscode", from: "https://two.example.com"))
  }

  func testOidcSignOutStopsAutoOpeningOnlyThatServer() {
    let store = SettingsStore(defaults: defaults)
    store.serverURL = "https://pantheon.example.com/pantheon"
    store.rememberRecentServer(URL(string: "https://pantheon.example.com/pantheon")!)

    store.stopAutoOpening(oidcServer: URL(string: "https://other.example.com")!)
    XCTAssertEqual(store.serverURL, "https://pantheon.example.com/pantheon")

    store.stopAutoOpening(oidcServer: URL(string: "https://PANTHEON.example.com/pantheon/")!)
    XCTAssertNil(store.serverURL)
    XCTAssertEqual(store.recentServers, ["https://pantheon.example.com/pantheon"])
  }

  func testOidcSignOutStopsAutoOpeningAnIPv6Server() {
    let store = SettingsStore(defaults: defaults)
    store.serverURL = "http://[::1]:6767"
    store.stopAutoOpening(oidcServer: URL(string: "http://[::1]:6768/")!)
    XCTAssertEqual(store.serverURL, "http://[::1]:6767")
    store.stopAutoOpening(oidcServer: URL(string: "http://[::1]:6767/pantheon/")!)
    XCTAssertNil(store.serverURL)
  }

  func testRefusedServerStaysPrefilledButIsNotReopened() {
    let store = SettingsStore(defaults: defaults)
    store.serverURL = "https://pantheon.example.com/pantheon"
    XCTAssertEqual(store.autoOpenServerURL, "https://pantheon.example.com/pantheon")

    store.suppressAutoOpening(oidcServer: URL(string: "https://other.example.com")!)
    XCTAssertEqual(store.autoOpenServerURL, "https://pantheon.example.com/pantheon")

    store.suppressAutoOpening(oidcServer: URL(string: "https://pantheon.example.com/pantheon/")!)
    XCTAssertEqual(store.serverURL, "https://pantheon.example.com/pantheon")
    XCTAssertNil(store.autoOpenServerURL)
    XCTAssertTrue(store.recentServers.isEmpty)
    // The suppression survives a relaunch.
    XCTAssertNil(SettingsStore(defaults: defaults).autoOpenServerURL)
    XCTAssertEqual(
      SettingsStore(defaults: defaults).serverURL, "https://pantheon.example.com/pantheon")

    // Reconnecting to the same server keeps it until a load succeeds.
    store.serverURL = "https://pantheon.example.com/pantheon"
    XCTAssertNil(store.autoOpenServerURL)
    store.connectionSucceeded()
    XCTAssertEqual(store.autoOpenServerURL, "https://pantheon.example.com/pantheon")
  }

  func testChoosingAnotherServerEndsTheSuppression() {
    let store = SettingsStore(defaults: defaults)
    store.serverURL = "https://pantheon.example.com"
    store.suppressAutoOpening(oidcServer: URL(string: "https://pantheon.example.com")!)
    store.serverURL = "https://other.example.com"
    XCTAssertEqual(store.autoOpenServerURL, "https://other.example.com")
    store.serverURL = "https://pantheon.example.com"
    XCTAssertEqual(store.autoOpenServerURL, "https://pantheon.example.com")
  }

  func testKnownServerURLMatchesByOrigin() {
    // A recorded server URL carries the workspace mount (/ml/pantheons); a deep
    // link matches by ORIGIN and reuses that recorded URL so the mount is
    // already present — no probe needed.
    let store = SettingsStore(defaults: defaults)
    store.rememberRecentServer(
      URL(string: "https://my-workspace.cloud.databricks.com/ml/pantheons")!)

    let known = store.knownServerURL(forOrigin: "https://my-workspace.cloud.databricks.com")
    XCTAssertEqual(
      known?.absoluteString, "https://my-workspace.cloud.databricks.com/ml/pantheons")
  }

  func testKnownServerURLReturnsNilForNeverConnectedOrigin() {
    let store = SettingsStore(defaults: defaults)
    store.rememberRecentServer(URL(string: "https://other.example.com")!)

    XCTAssertNil(store.knownServerURL(forOrigin: "https://never-seen.example.com"))
  }
}
