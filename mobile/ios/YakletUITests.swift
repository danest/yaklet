import XCTest

final class YakletUITests: XCTestCase {
  func testChannelAndReply() throws {
    let app = XCUIApplication()
    app.launch()
    let signIn = app.buttons["Continue as Ana"]
    if signIn.waitForExistence(timeout: 3) { signIn.tap() }
    let room = app.buttons["room-general"]
    XCTAssertTrue(room.waitForExistence(timeout: 10))
    room.tap()
    let input = app.descendants(matching: .any)["composer"]
    XCTAssertTrue(input.waitForExistence(timeout: 5))
    let sample = "iOS UI " + UUID().uuidString.prefix(8)
    input.tap()
    input.typeText(String(sample))
    app.buttons["Send"].tap()
    let row = app.staticTexts[String(sample)]
    XCTAssertTrue(row.waitForExistence(timeout: 8))
    let buttons = app.buttons.matching(identifier: "Message actions")
    buttons.element(boundBy: buttons.count - 1).tap()
    app.buttons["Reply in thread"].tap()
    XCTAssertTrue(app.navigationBars["Thread"].waitForExistence(timeout: 4))
  }
}
