//! Grab3D CC0 Low Poly animal showcase: static GLB scenes scaled to a uniform display size.

pub(crate) struct LowPolyAnimalSpec {
    pub slug: &'static str,
    pub name: &'static str,
    pub tris: u32,
    pub scale: f32,
}

pub(crate) const LOW_POLY_ANIMALS: &[LowPolyAnimalSpec] = &[
    LowPolyAnimalSpec {
        slug: "bear",
        name: "Bear",
        tris: 3000,
        scale: 0.8557,
    },
    LowPolyAnimalSpec {
        slug: "bird",
        name: "Bird",
        tris: 1990,
        scale: 12.23,
    },
    LowPolyAnimalSpec {
        slug: "bull",
        name: "Bull",
        tris: 2999,
        scale: 0.6789,
    },
    LowPolyAnimalSpec {
        slug: "chicken",
        name: "Chicken",
        tris: 2997,
        scale: 3.805,
    },
    LowPolyAnimalSpec {
        slug: "clownfish",
        name: "Clownfish",
        tris: 3000,
        scale: 15.46,
    },
    LowPolyAnimalSpec {
        slug: "cow",
        name: "Cow",
        tris: 2999,
        scale: 0.7058,
    },
    LowPolyAnimalSpec {
        slug: "crab",
        name: "Crab",
        tris: 5994,
        scale: 8.51,
    },
    LowPolyAnimalSpec {
        slug: "deer",
        name: "Deer",
        tris: 2996,
        scale: 0.9884,
    },
    LowPolyAnimalSpec {
        slug: "dolphin",
        name: "Dolphin",
        tris: 3000,
        scale: 0.6079,
    },
    LowPolyAnimalSpec {
        slug: "elephant",
        name: "Elephant",
        tris: 3000,
        scale: 0.3127,
    },
    LowPolyAnimalSpec {
        slug: "fox",
        name: "Fox",
        tris: 2999,
        scale: 1.701,
    },
    LowPolyAnimalSpec {
        slug: "great-white-shark",
        name: "Great White Shark",
        tris: 2000,
        scale: 0.3399,
    },
    LowPolyAnimalSpec {
        slug: "hippo",
        name: "Hippo",
        tris: 3000,
        scale: 0.4243,
    },
    LowPolyAnimalSpec {
        slug: "horse",
        name: "Horse",
        tris: 2996,
        scale: 0.7032,
    },
    LowPolyAnimalSpec {
        slug: "humpback-whale",
        name: "Humpback Whale",
        tris: 2000,
        scale: 0.1202,
    },
    LowPolyAnimalSpec {
        slug: "lion",
        name: "Lion",
        tris: 2998,
        scale: 0.6277,
    },
    LowPolyAnimalSpec {
        slug: "octopus",
        name: "Octopus",
        tris: 3999,
        scale: 0.6718,
    },
    LowPolyAnimalSpec {
        slug: "panda",
        name: "Panda",
        tris: 2996,
        scale: 1.066,
    },
    LowPolyAnimalSpec {
        slug: "parrot",
        name: "Parrot",
        tris: 2980,
        scale: 2.005,
    },
    LowPolyAnimalSpec {
        slug: "penguin",
        name: "Penguin",
        tris: 2992,
        scale: 1.472,
    },
    LowPolyAnimalSpec {
        slug: "pig",
        name: "Pig",
        tris: 3000,
        scale: 1.21,
    },
    LowPolyAnimalSpec {
        slug: "rabbit",
        name: "Rabbit",
        tris: 2999,
        scale: 3.741,
    },
    LowPolyAnimalSpec {
        slug: "rhino",
        name: "Rhino",
        tris: 2998,
        scale: 0.4478,
    },
    LowPolyAnimalSpec {
        slug: "sheep",
        name: "Sheep",
        tris: 2999,
        scale: 1.317,
    },
    LowPolyAnimalSpec {
        slug: "snake",
        name: "Snake",
        tris: 2498,
        scale: 3.414,
    },
    LowPolyAnimalSpec {
        slug: "wolf",
        name: "Wolf",
        tris: 2996,
        scale: 0.9981,
    },
];
