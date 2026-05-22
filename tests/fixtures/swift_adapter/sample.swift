// Fixture for the Swift adapter integration tests.
import Foundation
import SwiftUI

/// A protocol describing things that have a price.
public protocol Priced {
    var price: Double { get }
    func describe() -> String
}

/// An item available in the store.
public struct Item: Priced {
    public let id: String
    public var price: Double
    private var cachedTotal: Double = 0.0

    public init(id: String, price: Double) {
        self.id = id
        self.price = price
    }

    public func describe() -> String {
        return "Item(\(id), \(price))"
    }

    public static func makeSample() -> Item {
        return Item(id: "x", price: 0.0)
    }
}

@available(*, deprecated, message: "Use NewCart instead")
public class Cart {
    public var items: [Item] = []

    public init() {}

    public func add(_ item: Item) {
        items.append(item)
    }

    public func total() -> Double {
        var sum = 0.0
        for item in items {
            sum += item.price
        }
        return sum
    }

    deinit {
        items.removeAll()
    }
}

public actor Inventory {
    private var stock: [String: Int] = [:]

    public func setStock(_ id: String, count: Int) {
        stock[id] = count
    }
}

public enum Status: String {
    case pending
    case shipped
    case delivered = "DONE"
}

public typealias ItemList = [Item]

extension Item {
    public var doubledPrice: Double {
        return price * 2
    }
}

public func format(amount: Double) -> String {
    return String(format: "$%.2f", amount)
}
