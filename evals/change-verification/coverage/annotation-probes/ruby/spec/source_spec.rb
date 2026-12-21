RSpec.describe Worker do
  it("first", :slow) { expect(1).to eq(1) }
  it("second", :slow) { expect(2).to eq(2) }
  it("third", :slow) { expect(3).to eq(3) }
end
