// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The lines a kick and a snare are told by. Written by
//! `src/scripts/hits.py`: run it again rather than changing them here.

use super::Line;

/// How like a kick a candidate is.
pub(super) const KICK: Line = Line {
    weights: [
        5.9510, -0.2301, 12.4299, 3.3296, -2.7404, -3.7604, 6.0119, 2.8949, 4.5395, 0.5788, 6.6051,
        -0.0669, 10.2993, -1.4737, -4.5397, -2.8871, 3.1055, 4.6335, -2.0277, -4.6385, 4.1098,
        -1.3960, -11.4798, 6.8423, 2.3327, 1.1774, -0.8447, 0.8937, 6.0587, 2.1580, -0.6005,
        0.4382, -0.1180, 0.3093, -0.0612,
    ],
    bias: -11.7972,
    again: [0.4597, 0.4919, -0.9057, 2.7834],
    again_bias: 2.6466,
};

/// How like a snare or a clap a candidate is.
pub(super) const SNARE: Line = Line {
    weights: [
        0.8419, 0.7471, -0.9499, 4.1297, -0.0410, -0.0008, 4.0670, 4.9109, 3.6145, 2.0771, 0.7586,
        -2.6315, -3.8158, -2.5991, -3.0793, 3.1330, -6.8390, -12.1832, 0.4925, 4.7838, 7.1043,
        5.5313, 17.3025, -16.0155, 2.1860, 2.0857, 3.6939, 0.8018, -7.2614, -1.6486, 0.1280,
        -0.1032, 0.4636, 0.0639, 0.1607,
    ],
    bias: 5.4186,
    again: [0.7990, -0.0216, -5.5245, 9.3013],
    again_bias: -1.7176,
};
