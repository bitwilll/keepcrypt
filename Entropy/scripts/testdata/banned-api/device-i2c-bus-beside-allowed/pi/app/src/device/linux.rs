let i2c = I2c::with_bus(1).or_else(|_| I2c::with_bus(3))?;
